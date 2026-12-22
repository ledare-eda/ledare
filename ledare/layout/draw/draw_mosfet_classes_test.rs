// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Step 3 acceptance tests for `docs/proposals/done/mosfet_classes.md` ("The bands
//! and the placement by class"), all run on in-memory fixture descriptors
//! (shipped PDK descriptors are untouched):
//!
//! - Refusals & class views: mixed-class rows/frames, passive & cell rows in
//!   marked frames, narrow fingers/butted taps, flared dog-bone fingers, and
//!   class-view `uncontacted_nm`.
//! - Whole frames side by side: marked beside base, marked beside marked (at
//!   exact lookup-computed gap by placement and after real CP-SAT solve), and
//!   two base frames unchanged with omitted `device_class`.
//! - Marker bands & recorded bound slacks: plain frame, guard ring, and ring
//!   around a ring moved unevenly (via `Again` and real CP-SAT solve), with
//!   exact `Again` reproduction and `finish` passing.
//! - Bounds where one binds: large `poly_enclosure_nm` fixture refuses in
//!   placement naming row and shape.
//! - Shape inside band held to no outside space & G13 end caps: marked gate
//!   lengthened, stepped shared region both lengthened, placed-shape closer
//!   shoulder unlengthened, flared finger lengthened, base gate near a band
//!   stopped short, none faulted by `end_cap_findings` or `mos_markers`.
//! - `finish` marker check (`mos_markers`): band crossing n-well edge, and
//!   incompatible bands overlapping over empty space.
//! - Multi-marker classes sharing markers (A, A+B with crossing bands, C, and
//!   marker-free base): all 8 acceptance scenarios including abutting cells.
//! - Step 6, runs of classes within a frame ("Step 6 design"): each row's
//!   markers and each marker's runs and bands, a band's bound beyond a
//!   neighbour given whole in `Rows.beyond`, a connected well's markers with
//!   `own_wells`, two wells of a frame apart, and the rings refused.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Pin, Shape, cell, shape::Source as ShapeSource,
};
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkResistor, Polarity, Port,
    device, module, port,
};
use draw_inputs::{Inputs, Source};
use draw_lowering::Said;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{
    Boundary, Graph, Node, Pin as GraphPin, Segment, Spacing, Via, boundary, node,
    pin as graph_pin, segment,
};
use parameters_rust_proto::ledare::SingleCuts;
use pdk_rust_proto::ledare::{
    GdsLayer, Layer, MarkerLayer, MarkerSpace, MosClassLayout, MosMarker, Pdk, Rule, tap_distance,
};
use placed::facing::{self, Frame as FacingFrame, Row as FacingRow};
use placed_rust_proto::ledare::rows::{Frame as PlacedFrameMsg, Rows};
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Instances, Resistors, StatedGap, Taps, Transistors,
    Value, declared_row, stated_gap, value,
};
use relaxed_room::{Kept, Room};
use statements_rust_proto::ledare::{Statement, Statements, statement};
use tech::{LeastRows, Tech};

const SINGLE_CUTS_WHY: &str = "single cuts for test inverter landing";

fn runfile_bytes(env_var: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} rlocation"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} not in runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("read {env_var}: {e}"))
}

fn gf180_base_pdk() -> Pdk {
    Pdk::decode_from_slice(&runfile_bytes("GF180MCUD")).expect("decode pdk")
}

fn inverter_graph() -> Graph {
    Graph::decode_from_slice(&runfile_bytes("INVERTER_GRAPH")).expect("decode inverter graph")
}

/// Builds a gf180mcuD fixture descriptor with Dualgate (`thick_oxide`) plus
/// optional multi-marker classes (`class_a`: [mark_a], `class_ab`: [mark_a,
/// mark_b], `class_c`: [mark_c]) and configurable overrides.
struct FixtureOptions {
    poly_enclosure_nm: i64,
    tap_min_width_nm: i64,
    with_shared_markers: bool,
    allow_nwell_holes: bool,
    // mark_c's own least space, which step 6's fixture raises so that the
    // bound between two of its bands binds beyond a neighbour.
    mark_c_space_nm: i64,
    // Step 6's markers of the fixture: `mark_l` of `class_l`, without
    // `own_wells`, changing no figure and giving no space to n-wells
    // (SKY130's lvtn as the package's deck codes it); `mark_s` of `class_s`,
    // a figure below the base's (diffusion's space, 200 nm against 280);
    // and n-well figures of `mark_b`'s above `mark_a`'s and the base's.
    with_step6_markers: bool,
}

impl Default for FixtureOptions {
    fn default() -> Self {
        Self {
            poly_enclosure_nm: 220,
            tap_min_width_nm: 0,
            with_shared_markers: true,
            allow_nwell_holes: false,
            mark_c_space_nm: 600,
            with_step6_markers: false,
        }
    }
}

fn gf180_fixture_tech(opts: FixtureOptions) -> Tech {
    Tech::new(gf180_fixture_pdk(opts)).expect("valid gf180 fixture tech")
}

fn gf180_fixture_pdk(opts: FixtureOptions) -> Pdk {
    let mut pdk = gf180_base_pdk();
    if opts.with_shared_markers {
        let template = pdk
            .device_classes
            .iter()
            .find(|d| d.name == "thick_oxide")
            .expect("thick_oxide class")
            .clone();
        for extra in ["class_a", "class_ab", "class_c"] {
            let mut dev = template.clone();
            dev.name = extra.to_string();
            pdk.device_classes.push(dev);
        }
        if let Some(tap_distance::Answer::Limits(limits)) = &mut pdk
            .signoff
            .get_or_insert_default()
            .tap_distance
            .get_or_insert_default()
            .answer
        {
            let hv_rules: Vec<_> = limits
                .rules
                .iter()
                .filter(|r| r.device_class == "thick_oxide")
                .cloned()
                .collect();
            for extra in ["class_a", "class_ab", "class_c"] {
                for r in &hv_rules {
                    let mut cloned = r.clone();
                    cloned.device_class = extra.to_string();
                    limits.rules.push(cloned);
                }
            }
        }
    }
    let layout = pdk.layout.get_or_insert_default();
    // The fixture states Dualgate's figures of its own, in place of the
    // shipped descriptor's.
    layout.layers.retain(|l| l.name != "dualgate");
    layout.mos_markers.clear();
    if opts.allow_nwell_holes {
        layout.nwell_hole_rule.clear();
    }
    let add_layer = |layers: &mut Vec<Layer>, name: &str, gds: i32, width: i64, space: i64| {
        layers.push(Layer {
            name: name.to_string(),
            gds: MessageField::some(GdsLayer {
                layer: gds,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: width,
            min_space_nm: space,
            ..Default::default()
        });
    };
    add_layer(&mut layout.layers, "dualgate", 55, 440, 440);
    let mut dg_layers = vec![
        MarkerLayer {
            name: "nwell".to_string(),
            min_space_nm: 1700,
            ..Default::default()
        },
        MarkerLayer {
            name: "diff".to_string(),
            min_width_nm: 300,
            min_space_nm: 360,
            ..Default::default()
        },
    ];
    if opts.tap_min_width_nm > 0 {
        dg_layers.push(MarkerLayer {
            name: "tap".to_string(),
            min_width_nm: opts.tap_min_width_nm,
            ..Default::default()
        });
    }
    layout.mos_markers.push(MosMarker {
        layer: "dualgate".to_string(),
        diffusion_enclosure_nm: 320,
        poly_enclosure_nm: opts.poly_enclosure_nm,
        own_wells: true,
        layers: dg_layers,
        rules: vec![
            Rule {
                layer: "poly".to_string(),
                other: "diff".to_string(),
                space_nm: Some(300),
                ..Default::default()
            },
            Rule {
                layer: "nwell".to_string(),
                other: "diff".to_string(),
                space_nm: Some(600),
                enclosure_nm: Some(600),
                ..Default::default()
            },
            Rule {
                layer: "nwell".to_string(),
                other: "tap".to_string(),
                space_nm: Some(160),
                ..Default::default()
            },
        ],
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 240,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 240,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 240,
                ..Default::default()
            },
        ],
        uncontacted_nm: 400,
        ..Default::default()
    });
    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".to_string(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".to_string(),
            markers: vec!["dualgate".to_string()],
            ..Default::default()
        },
    ];

    if opts.with_shared_markers {
        add_layer(&mut layout.layers, "mark_a", 201, 400, 400);
        add_layer(&mut layout.layers, "mark_b", 202, 500, 500);
        add_layer(&mut layout.layers, "mark_c", 203, 600, opts.mark_c_space_nm);
        // mark_a has larger diffusion enclosure (730 > 430 nwell enc > 200) and
        // diff-tap space (900 nm) and nwell outside space (2000 nm); mark_b has
        // larger poly enclosure (800 > 150), uncontacted_nm (420 > 360),
        // poly-diff space (320 > 260), and poly outside space (1600 nm) so on
        // class_ab their bands genuinely cross and BOTH markers independently
        // govern row dimensions and clearances!
        layout.mos_markers.push(MosMarker {
            layer: "mark_a".to_string(),
            diffusion_enclosure_nm: 730,
            poly_enclosure_nm: 150,
            own_wells: true,
            layers: vec![MarkerLayer {
                name: "nwell".to_string(),
                min_space_nm: 1600,
                ..Default::default()
            }],
            rules: vec![
                Rule {
                    layer: "poly".to_string(),
                    other: "diff".to_string(),
                    space_nm: Some(260),
                    ..Default::default()
                },
                Rule {
                    layer: "diff".to_string(),
                    other: "tap".to_string(),
                    space_nm: Some(900),
                    ..Default::default()
                },
                Rule {
                    layer: "tap".to_string(),
                    other: "diff".to_string(),
                    space_nm: Some(900),
                    ..Default::default()
                },
            ],
            outside: vec![
                MarkerSpace {
                    layer: "diff".to_string(),
                    space_nm: 250,
                    ..Default::default()
                },
                MarkerSpace {
                    layer: "poly".to_string(),
                    space_nm: 250,
                    ..Default::default()
                },
                MarkerSpace {
                    layer: "nwell".to_string(),
                    space_nm: 2000,
                    ..Default::default()
                },
                MarkerSpace {
                    layer: "mark_c".to_string(),
                    space_nm: 800,
                    ..Default::default()
                },
            ],
            uncontacted_nm: 360,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "mark_b".to_string(),
            diffusion_enclosure_nm: 200,
            poly_enclosure_nm: 800,
            own_wells: false,
            layers: vec![MarkerLayer {
                name: "nwell".to_string(),
                min_space_nm: 1800,
                ..Default::default()
            }],
            rules: vec![Rule {
                layer: "poly".to_string(),
                other: "diff".to_string(),
                space_nm: Some(320),
                ..Default::default()
            }],
            outside: vec![
                MarkerSpace {
                    layer: "diff".to_string(),
                    space_nm: 220,
                    ..Default::default()
                },
                MarkerSpace {
                    layer: "poly".to_string(),
                    space_nm: 1600,
                    ..Default::default()
                },
                MarkerSpace {
                    layer: "nwell".to_string(),
                    space_nm: 220,
                    ..Default::default()
                },
            ],
            uncontacted_nm: 420,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "mark_c".to_string(),
            diffusion_enclosure_nm: 260,
            poly_enclosure_nm: 200,
            own_wells: true,
            outside: vec![
                MarkerSpace {
                    layer: "diff".to_string(),
                    space_nm: 200,
                    ..Default::default()
                },
                MarkerSpace {
                    layer: "poly".to_string(),
                    space_nm: 200,
                    ..Default::default()
                },
                MarkerSpace {
                    layer: "nwell".to_string(),
                    space_nm: 200,
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        layout.mos_classes.extend([
            MosClassLayout {
                device_class: "class_a".to_string(),
                markers: vec!["mark_a".to_string()],
                ..Default::default()
            },
            MosClassLayout {
                device_class: "class_ab".to_string(),
                markers: vec!["mark_a".to_string(), "mark_b".to_string()],
                ..Default::default()
            },
            MosClassLayout {
                device_class: "class_c".to_string(),
                markers: vec!["mark_c".to_string()],
                ..Default::default()
            },
        ]);
    }
    if opts.with_step6_markers {
        add_step6_markers(&mut pdk);
    }
    pdk
}

/// Step 6's markers of the fixture ([`FixtureOptions::with_step6_markers`]),
/// their classes copies of `core`'s, with its tap distances.
fn add_step6_markers(pdk: &mut Pdk) {
    let template = pdk
        .device_classes
        .iter()
        .find(|d| d.name == "core")
        .expect("core class")
        .clone();
    for extra in ["class_l", "class_s"] {
        let mut dev = template.clone();
        dev.name = extra.to_string();
        pdk.device_classes.push(dev);
    }
    if let Some(tap_distance::Answer::Limits(limits)) = &mut pdk
        .signoff
        .get_or_insert_default()
        .tap_distance
        .get_or_insert_default()
        .answer
    {
        let core_rules: Vec<_> = limits
            .rules
            .iter()
            .filter(|r| r.device_class == "core" || r.device_class.is_empty())
            .cloned()
            .collect();
        for extra in ["class_l", "class_s"] {
            for r in &core_rules {
                let mut cloned = r.clone();
                cloned.device_class = extra.to_string();
                limits.rules.push(cloned);
            }
        }
    }
    let layout = pdk.layout.get_or_insert_default();
    for (name, gds) in [("mark_l", 231), ("mark_s", 232)] {
        layout.layers.push(Layer {
            name: name.to_string(),
            gds: MessageField::some(GdsLayer {
                layer: gds,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 400,
            min_space_nm: 400,
            ..Default::default()
        });
    }
    let outside = |extra: &[(&str, i64)]| -> Vec<MarkerSpace> {
        [("diff", 200), ("tap", 200), ("poly", 200)]
            .iter()
            .chain(extra.iter())
            .map(|(layer, space)| MarkerSpace {
                layer: (*layer).to_string(),
                space_nm: *space,
                ..Default::default()
            })
            .collect()
    };
    layout.mos_markers.push(MosMarker {
        layer: "mark_l".to_string(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 200,
        own_wells: false,
        outside: outside(&[("mark_c", 300)]),
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_s".to_string(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 200,
        own_wells: false,
        layers: vec![MarkerLayer {
            name: "diff".to_string(),
            min_space_nm: 200,
            ..Default::default()
        }],
        outside: outside(&[]),
        ..Default::default()
    });
    let b = layout
        .mos_markers
        .iter_mut()
        .find(|m| m.layer == "mark_b")
        .expect("mark_b");
    b.rules.extend([
        Rule {
            layer: "nwell".to_string(),
            other: "diff".to_string(),
            space_nm: Some(1200),
            enclosure_nm: Some(1200),
            ..Default::default()
        },
        Rule {
            layer: "nwell".to_string(),
            other: "tap".to_string(),
            space_nm: Some(900),
            ..Default::default()
        },
    ]);
    layout.mos_classes.extend([
        MosClassLayout {
            device_class: "class_l".to_string(),
            markers: vec!["mark_l".to_string()],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "class_s".to_string(),
            markers: vec!["mark_s".to_string()],
            ..Default::default()
        },
    ]);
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

fn str_val(text: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(text.into())),
        ..Default::default()
    })
}

fn bool_val(flag: bool) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Bool(flag)),
        ..Default::default()
    })
}

fn rect_of(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.expect("rect set");
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn rect_msg(
    r: Rect,
) -> MessageField<cell_rust_proto::ledare::Rect, buffa::Inline<cell_rust_proto::ledare::Rect>> {
    MessageField::some(cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    })
}

fn port_msg(name: &str, dir: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn mos_device(
    tech: &Tech,
    name: &str,
    class: &str,
    polarity: Polarity,
    [d, g, s, b]: [&str; 4],
    finger_width_nm: i64,
    fingers: i32,
) -> Device {
    let dc = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == class)
        .unwrap_or_else(|| panic!("no device class {class}"));
    let model = match polarity {
        Polarity::NMOS => dc.nmos.as_option().expect("nmos"),
        Polarity::PMOS => dc.pmos.as_option().expect("pmos"),
        _ => panic!("polarity"),
    };
    let length_nm = dc
        .nmos
        .as_option()
        .map(|m| m.min_length_nm)
        .unwrap_or(0)
        .max(dc.pmos.as_option().map(|m| m.min_length_nm).unwrap_or(0))
        .max(model.min_length_nm);
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            cell: model.cell.clone(),
            device_class: class.into(),
            polarity: EnumValue::from(polarity),
            finger_width_nm,
            length_nm,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn tap_decl(name: &str, net: &str, ring: &str, around: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Taps(Box::new(Taps {
            name: name.into(),
            net: net.into(),
            ring: ring.into(),
            around: around.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn tx_decl(name: &str, left: &[&str], sd: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: name.into(),
            left: left.iter().map(|s| (*s).to_string()).collect(),
            sd: str_val(sd),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn place_decls(
    tag: &str,
    tech: &Tech,
    package: &Package,
    declarations: &Declarations,
    statements: &Statements,
    carried: rows_placing::Carried,
) -> Result<rows_placing::Placement, rows_placing::Failed> {
    rows_placing::placement(
        &rows_placing::Inputs {
            block: tag,
            parameters: &empty_parameters(),
            package,
            tech,
            declarations,
            statements,
            part: None,
            form: rows_placing::Form::Script,
        },
        carried,
    )
}

type BoundSlack = (String, String, i64, i64, i64);

struct DrawnInverter {
    pre_rows: Rows,
    moved_rows: Option<Rows>,
    solver_gaps: Vec<(String, String, i64)>,
    cell: Geometry,
    drawing: draw_rows::Drawing,
    inputs: Inputs,
    slacks: Vec<BoundSlack>,
    // What `draw` writes of the finished cell, by its flag: `--cells`,
    // `--circuit`, ....
    files: Vec<(&'static str, Vec<u8>)>,
}

type FrameFacingData = (
    Vec<(String, Rect, String)>,
    Vec<Option<String>>,
    Vec<Option<placed::Edges>>,
);

/// Builds a routing graph whose asymmetric `Spacing` constraints force the
/// CP-SAT lowering solver to widen different row gaps unevenly (triggering
/// `Again` re-placement).
fn uneven_widen_graph(rows_msg: &Rows, ring_mode: RingMode) -> Graph {
    match ring_mode {
        RingMode::Plain => {
            let mut g = inverter_graph();
            g.spacings.push(Spacing {
                name: "spread_top".into(),
                a: vec!["vdd".into()],
                b: vec!["a".into()],
                times: 6,
                ..Default::default()
            });
            g.spacings.push(Spacing {
                name: "spread_bot".into(),
                a: vec!["a".into()],
                b: vec!["vss".into()],
                times: 4,
                ..Default::default()
            });
            g
        }
        RingMode::GuardRing | RingMode::RingAroundRing | RingMode::AnnulusRing => {
            let find_pin = |prefix: &str| {
                rows_msg
                    .pins
                    .iter()
                    .find(|p| p.name.starts_with(prefix))
                    .unwrap_or_else(|| panic!("no pin with prefix {prefix}"))
                    .clone()
            };
            let (p0, p1, p2) = match ring_mode {
                RingMode::GuardRing => (
                    find_pin("vdd."),
                    find_pin("pmos.gp.gate."),
                    find_pin("nmos.gn.gate."),
                ),
                RingMode::RingAroundRing => (
                    find_pin("outer_top."),
                    find_pin("pmos.gp.gate."),
                    find_pin("nmos.gn.gate."),
                ),
                RingMode::AnnulusRing => (
                    find_pin("outer_top."),
                    find_pin("inner_top."),
                    find_pin("nmos.gn.gate."),
                ),
                RingMode::Plain => unreachable!(),
            };
            spread_graph([&p0, &p1, &p2], matches!(ring_mode, RingMode::AnnulusRing))
        }
    }
}

/// A routing graph of three pins, each run to the right edge on m2, and
/// `Spacing`s that widen the gaps between the first two and the last two
/// unevenly, so that the CP-SAT lowering moves the rows between them and
/// native placement places them `Again`; for an annulus, the first two pins'
/// vias straight over them.
fn spread_graph([p0, p1, p2]: [&placed_rust_proto::ledare::rows::Pin; 3], annulus: bool) -> Graph {
    let mut nodes = Vec::new();
    let mut segments = Vec::new();
    for (idx, pin) in [&p0, &p1, &p2].iter().enumerate() {
        let p_name = format!("p_{idx}");
        let v_name = format!("v_{idx}");
        let b_name = format!("b_{idx}");
        nodes.push(Node {
            kind: Some(node::Kind::Pin(Box::new(GraphPin {
                name: p_name.clone(),
                source: pin.name.clone(),
                native_area: EnumValue::from(graph_pin::NativeArea::AUTO),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let direct_via = annulus && idx < 2;
        nodes.push(Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: v_name.clone(),
                bottom: "m1".into(),
                top: "m2".into(),
                at: if direct_via {
                    Some(p_name.clone())
                } else {
                    None
                },
                ..Default::default()
            }))),
            ..Default::default()
        });
        nodes.push(Node {
            kind: Some(node::Kind::Boundary(Box::new(Boundary {
                name: b_name.clone(),
                layer: "m2".into(),
                side: EnumValue::from(boundary::Side::RIGHT),
                ..Default::default()
            }))),
            ..Default::default()
        });
        if !direct_via {
            let m1_dir = if annulus {
                segment::Direction::UP
            } else {
                segment::Direction::RIGHT
            };
            segments.push(Segment {
                name: format!("s1_{idx}"),
                layer: "m1".into(),
                start: p_name,
                end: v_name.clone(),
                direction: EnumValue::from(m1_dir),
                ..Default::default()
            });
        }
        segments.push(Segment {
            name: format!("s2_{idx}"),
            layer: "m2".into(),
            start: v_name,
            end: b_name,
            direction: EnumValue::from(segment::Direction::RIGHT),
            ..Default::default()
        });
    }
    Graph {
        nodes,
        segments,
        spacings: vec![
            Spacing {
                name: "spread_top".into(),
                a: vec![p0.shape.net.clone()],
                b: vec![p1.shape.net.clone()],
                times: 22,
                ..Default::default()
            },
            Spacing {
                name: "spread_bot".into(),
                a: vec![p1.shape.net.clone()],
                b: vec![p2.shape.net.clone()],
                times: 18,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Draw a placed inverter/ring frame through placement, real CP-SAT lowering,
/// `applied`, and `draw_finishing::checked`. When `widen_unevenly` is true,
/// adds asymmetric routing spacings so the solver genuinely moves rows unevenly.
fn draw_and_finish_single_frame_inverter(
    tag: &str,
    tech: Tech,
    class: &str,
    n_width_nm: i64,
    p_width_nm: i64,
    ring_mode: RingMode,
    widen_unevenly: bool,
) -> DrawnInverter {
    let (ports, nets, devices) = match ring_mode {
        RingMode::Plain => (
            vec![
                port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
                port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            vec!["a".into(), "vdd".into(), "vss".into(), "y".into()],
            vec![
                mos_device(
                    &tech,
                    "MN",
                    class,
                    Polarity::NMOS,
                    ["y", "a", "vss", "vss"],
                    n_width_nm,
                    1,
                ),
                mos_device(
                    &tech,
                    "MP",
                    class,
                    Polarity::PMOS,
                    ["y", "a", "vdd", "vdd"],
                    p_width_nm,
                    1,
                ),
            ],
        ),
        RingMode::GuardRing | RingMode::RingAroundRing => (
            Vec::new(),
            vec![
                "dn".into(),
                "gn".into(),
                "sn".into(),
                "dp".into(),
                "gp".into(),
                "sp".into(),
                "vdd".into(),
                "vss".into(),
            ],
            vec![
                mos_device(
                    &tech,
                    "MN",
                    class,
                    Polarity::NMOS,
                    ["dn", "gn", "sn", "vss"],
                    n_width_nm,
                    1,
                ),
                mos_device(
                    &tech,
                    "MP",
                    class,
                    Polarity::PMOS,
                    ["dp", "gp", "sp", "vdd"],
                    p_width_nm,
                    1,
                ),
            ],
        ),
        RingMode::AnnulusRing => (
            Vec::new(),
            vec![
                "dn".into(),
                "gn".into(),
                "sn".into(),
                "vdd".into(),
                "vss".into(),
            ],
            vec![mos_device(
                &tech,
                "MN",
                class,
                Polarity::NMOS,
                ["dn", "gn", "sn", "vss"],
                n_width_nm,
                1,
            )],
        ),
    };
    let module = Module {
        name: tag.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: module.name.clone(),
        modules: vec![module],
        ..Default::default()
    };
    let rows = match ring_mode {
        RingMode::Plain => vec![
            tap_decl("vdd", "vdd", "", ""),
            tx_decl("pmos", &["MP"], "up"),
            tx_decl("nmos", &["MN"], "down"),
            tap_decl("vss", "vss", "", ""),
        ],
        RingMode::GuardRing => vec![
            tap_decl("vdd", "vdd", "", ""),
            tx_decl("pmos", &["MP"], "up"),
            tap_decl("r_top", "vss", "nring", ""),
            tx_decl("nmos", &["MN"], "down"),
            tap_decl("vss", "vss", "nring", ""),
        ],
        RingMode::RingAroundRing => vec![
            tap_decl("outer_top", "vss", "outer", "inner"),
            tap_decl("inner_top", "vdd", "inner", ""),
            tx_decl("pmos", &["MP"], "up"),
            tap_decl("inner_bot", "vdd", "inner", ""),
            tap_decl("outer_bot", "vss", "outer", "inner"),
            tx_decl("nmos", &["MN"], "down"),
        ],
        RingMode::AnnulusRing => vec![
            tap_decl("outer_top", "vdd", "outer", "inner"),
            tap_decl("inner_top", "vss", "inner", ""),
            tx_decl("nmos", &["MN"], "down"),
            tap_decl("inner_bot", "vss", "inner", ""),
            tap_decl("outer_bot", "vdd", "outer", "inner"),
        ],
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    };
    draw_and_finish_frame(tag, tech, package, declarations, &|pre_rows: &Rows| {
        if widen_unevenly {
            uneven_widen_graph(pre_rows, ring_mode)
        } else {
            match ring_mode {
                RingMode::Plain => inverter_graph(),
                RingMode::GuardRing | RingMode::RingAroundRing | RingMode::AnnulusRing => {
                    Graph::default()
                }
            }
        }
    })
}

/// Draws `declarations` of `package` through placement, the real CP-SAT
/// lowering on the graph that `graph_of` gives of the rows as placed,
/// `applied` and `draw_finishing::checked`, with vdd and vss, where the
/// module has them, on single cuts.
fn draw_and_finish_frame(
    tag: &str,
    tech: Tech,
    package: Package,
    declarations: Declarations,
    graph_of: &dyn Fn(&Rows) -> Graph,
) -> DrawnInverter {
    let nets: Vec<String> = package
        .modules
        .iter()
        .filter(|m| m.name == package.top)
        .flat_map(|m| match &m.body {
            Some(module::Body::Netlist(n)) => n.nets.clone(),
            _ => Vec::new(),
        })
        .filter(|n| n == "vdd" || n == "vss")
        .collect();
    let statements = Statements {
        statements: vec![Statement {
            kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
                nets,
                why: Some(SINGLE_CUTS_WHY.into()),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let outcome = place_decls(
        tag,
        &tech,
        &package,
        &declarations,
        &statements,
        rows_placing::Carried::default(),
    )
    .unwrap_or_else(|e| panic!("{tag}: placement failed: {e:?}"));
    let pre_rows = outcome.placed.rows.as_option().expect("rows").clone();

    // Compute bound slacks for reporting.
    let offsets: HashMap<&str, i64> = pre_rows
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r.offset))
        .collect();
    let slacks: Vec<BoundSlack> = pre_rows
        .marker_bounds
        .iter()
        .map(|b| {
            let actual = offsets[b.upper.as_str()] - offsets[b.lower.as_str()];
            (
                b.lower.clone(),
                b.upper.clone(),
                b.least,
                actual,
                actual - b.least,
            )
        })
        .collect();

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
        statements,
    };
    let rows_file = std::env::temp_dir().join(format!(
        "draw_mosfet_classes_{}_{}.binpb",
        std::process::id(),
        tag
    ));
    std::fs::write(&rows_file, pre_rows.encode_to_vec()).expect("write rows");
    let mut drawing =
        draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows");
    let _ = std::fs::remove_file(&rows_file);

    let graph = graph_of(&pre_rows);
    let expanded = Expanded {
        graph: MessageField::some(graph),
        ..Default::default()
    };
    let diagram_file = std::env::temp_dir().join(format!(
        "draw_mosfet_classes_{}_{}.stk",
        std::process::id(),
        tag
    ));
    std::fs::write(&diagram_file, "").expect("write temp diagram");
    let said = Said {
        block: tag,
        name: "inv.stk",
        path: diagram_file.as_os_str(),
        script: false,
    };
    let lowered = draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[])
        .unwrap_or_else(|e| {
            let _ = std::fs::remove_file(&diagram_file);
            panic!("{tag}: lowering failed: {:?}", e.failure)
        });
    let moved_rows = lowered
        .moved
        .as_ref()
        .and_then(|p| p.rows.as_option())
        .cloned();
    let solver_gaps: Vec<(String, String, i64)> = lowered
        .choices
        .gaps
        .iter()
        .map(|g| (g.upper.clone(), g.lower.clone(), g.nm))
        .collect();
    draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
    .unwrap_or_else(|e| panic!("{tag}: apply failed: {:?}", e.failure));
    draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said)
        .unwrap_or_else(|e| panic!("{tag}: said failed: {:?}", e.failure));
    let _ = std::fs::remove_file(&diagram_file);
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{tag}: finish failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: finish refusal: {:?}",
        checked.refusal
    );
    let cell = drawing.cell.clone();
    let files = checked
        .written
        .as_ref()
        .map(|w| w.files.clone())
        .unwrap_or_default();
    DrawnInverter {
        pre_rows,
        moved_rows,
        solver_gaps,
        cell,
        drawing,
        inputs,
        slacks,
        files,
    }
}

#[derive(Clone, Copy)]
enum RingMode {
    Plain,
    GuardRing,
    RingAroundRing,
    AnnulusRing,
}

/// Converts a placed frame message into a `facing::Frame` for exact lookup comparison.
fn facing_frame_of<'a>(
    rows_msg: &'a Rows,
    frame: &'a PlacedFrameMsg,
    shapes: &'a [spacing::Shape<'a>],
    owners: &'a [Option<&'a str>],
    edges: &'a [Option<placed::Edges>],
) -> FacingFrame<'a> {
    let f_rows: Vec<FacingRow<'a>> = rows_msg
        .rows
        .iter()
        .filter(|r| r.frame == frame.name)
        .map(|r| FacingRow {
            name: r.name.as_str(),
            offset: r.offset,
            envelope: rect_of(r.envelope.as_option()),
            clearance: r.clearance,
            cells: frame.cells.iter().any(|c| c == &r.name),
        })
        .collect();
    FacingFrame {
        rows: f_rows,
        shapes: shapes.to_vec(),
        owners: owners.to_vec(),
        edges: edges.to_vec(),
        groups: Vec::new(),
        device_class: (!frame.device_class.is_empty()).then_some(frame.device_class.as_str()),
        mixed: None,
    }
}

fn extract_frame_facing_data(rows_msg: &Rows, frame: &PlacedFrameMsg) -> FrameFacingData {
    let mut owner_map: HashMap<(&str, Rect, &str), &str> = HashMap::new();
    for o in &rows_msg.owners {
        let s = &rows_msg.shapes[o.shape as usize];
        owner_map.insert(
            (
                s.layer.as_str(),
                rect_of(s.rect.as_option()),
                s.net.as_str(),
            ),
            o.row.as_str(),
        );
    }
    let mut edge_map: HashMap<(&str, Rect, &str), placed::Edges> = HashMap::new();
    for e in &rows_msg.edges {
        let s = &rows_msg.shapes[e.shape as usize];
        let lo = e.bottom.as_option().expect("bottom");
        let hi = e.top.as_option().expect("top");
        edge_map.insert(
            (
                s.layer.as_str(),
                rect_of(s.rect.as_option()),
                s.net.as_str(),
            ),
            ((lo.row.clone(), lo.above), (hi.row.clone(), hi.above)),
        );
    }
    let mut shapes = Vec::new();
    let mut owners = Vec::new();
    let mut edges = Vec::new();
    for s in &frame.shapes {
        let r = rect_of(s.rect.as_option());
        let key = (s.layer.as_str(), r, s.net.as_str());
        shapes.push((s.layer.clone(), r, s.net.clone()));
        owners.push(owner_map.get(&key).map(|o| (*o).to_string()));
        edges.push(edge_map.get(&key).cloned());
    }
    (shapes, owners, edges)
}

#[test]
fn mixed_class_rows_and_forbidden_rows_in_marked_frames_are_refused_and_mixed_frames_place() {
    let tech = gf180_fixture_tech(FixtureOptions::default());

    // 1. Mixed-class row (core + thick_oxide in one row).
    let mixed_row_mod = Module {
        name: "mixed_row".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".into(), "g".into(), "vss".into()],
            devices: vec![
                mos_device(
                    &tech,
                    "M1",
                    "core",
                    Polarity::NMOS,
                    ["d", "g", "vss", "vss"],
                    600,
                    1,
                ),
                mos_device(
                    &tech,
                    "M2",
                    "thick_oxide",
                    Polarity::NMOS,
                    ["d", "g", "vss", "vss"],
                    600,
                    1,
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mixed_row_pkg = Package {
        top: "mixed_row".into(),
        modules: vec![mixed_row_mod],
        ..Default::default()
    };
    let mixed_row_decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                tx_decl("nmos", &["M1", "M2"], "up"),
                tap_decl("vss", "vss", "", ""),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = place_decls(
        "mixed_row",
        &tech,
        &mixed_row_pkg,
        &mixed_row_decls,
        &Statements::default(),
        rows_placing::Carried::default(),
    )
    .expect_err("mixed-class row must be refused");
    let words = err.refusal().expect("refusal words");
    assert!(
        words.contains("core")
            && words.contains("thick_oxide")
            && words.contains("give each class a row of its own"),
        "unexpected mixed-class row refusal: {words}"
    );

    // 2. Mixed-class frame (core row + thick_oxide row in one frame): placed
    // since step 6 (proposals/done/mosfet_classes.md, "Step 6 design"), its rows
    // recording their markers and the band over the thick-oxide run alone.
    let mixed_frame_decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                tx_decl("n_core", &["M1"], "up"),
                tx_decl("n_hv", &["M2"], "down"),
                tap_decl("vss", "vss", "", ""),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let placed = place_decls(
        "mixed_frame",
        &tech,
        &mixed_row_pkg,
        &mixed_frame_decls,
        &Statements::default(),
        rows_placing::Carried::default(),
    )
    .unwrap_or_else(|e| panic!("a mixed-class frame places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let markers: Vec<(&str, Vec<&str>)> = rows
        .rows
        .iter()
        .map(|r| {
            (
                r.name.as_str(),
                r.markers.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        markers,
        vec![
            ("n_core", vec![]),
            ("n_hv", vec!["dualgate"]),
            ("vss", vec!["dualgate"]),
        ]
    );
    assert!(rows.frames.is_empty() || rows.frames.iter().all(|f| f.device_class.is_empty()));
    let bands: Vec<&cell_rust_proto::ledare::Shape> = rows
        .shapes
        .iter()
        .filter(|s| s.layer == "dualgate")
        .collect();
    assert_eq!(bands.len(), 1, "one band over the thick-oxide run");

    // 3. Passive row (resistor) inside a marked frame is refused.
    let res_cell = tech.pdk().resistor_classes[0].cell.clone();
    let res_mod = Module {
        name: "marked_with_res".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".into(), "g".into(), "vss".into()],
            devices: vec![
                mos_device(
                    &tech,
                    "M1",
                    "thick_oxide",
                    Polarity::NMOS,
                    ["d", "g", "vss", "vss"],
                    600,
                    1,
                ),
                Device {
                    name: "R1".into(),
                    kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                        a: "d".into(),
                        b: "vss".into(),
                        body: "vss".into(),
                        cell: res_cell,
                        width_nm: 1000,
                        length_nm: 4000,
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
    let res_pkg = Package {
        top: "marked_with_res".into(),
        modules: vec![res_mod],
        ..Default::default()
    };
    let res_decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                tx_decl("nmos", &["M1"], "up"),
                tap_decl("vss", "vss", "", ""),
                DeclaredRow {
                    row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                        name: str_val("res"),
                        left: vec!["R1".into()],
                        tap: str_val("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = place_decls(
        "marked_with_res",
        &tech,
        &res_pkg,
        &res_decls,
        &Statements::default(),
        rows_placing::Carried::default(),
    )
    .expect_err("passive row in marked frame must be refused");
    let words = err.refusal().expect("refusal words");
    assert!(
        words.contains("thick_oxide") && words.contains("frame"),
        "unexpected passive-in-marked-frame refusal: {words}"
    );

    // 4. Cell row (`Instances`) inside a marked frame is refused.
    let sub_mod = Module {
        name: "sub".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port_msg("p", port::Direction::INOUT, port::Role::SIGNAL)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["p".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_cell_mod = Module {
        name: "marked_with_cell".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".into(), "g".into(), "vss".into()],
            devices: vec![mos_device(
                &tech,
                "M1",
                "thick_oxide",
                Polarity::NMOS,
                ["d", "g", "vss", "vss"],
                600,
                1,
            )],
            instances: vec![Instance {
                name: "X1".into(),
                module: "sub".into(),
                connections: vec![Connection {
                    port: "p".into(),
                    net: "d".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let sub_lib = Library {
        top: "sub".into(),
        pdk: "gf180mcuD".into(),
        cells: vec![Cell {
            name: "sub".into(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".into(),
                    rect: rect_msg(Rect::new(0, 0, 500, 500)),
                    net: "p".into(),
                    ..Default::default()
                }],
                pins: vec![Pin {
                    layer: "m1".into(),
                    rect: rect_msg(Rect::new(0, 0, 500, 500)),
                    net: "p".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let cell_pkg = Package {
        top: "marked_with_cell".into(),
        modules: vec![top_cell_mod, sub_mod],
        ..Default::default()
    };
    let cell_decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                tx_decl("nmos", &["M1"], "up"),
                tap_decl("vss", "vss", "", ""),
                DeclaredRow {
                    row: Some(declared_row::Row::Instances(Box::new(Instances {
                        name: str_val("cells"),
                        left: vec!["X1".into()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = place_decls(
        "marked_with_cell",
        &tech,
        &cell_pkg,
        &cell_decls,
        &Statements::default(),
        rows_placing::Carried {
            cells: vec![sub_lib],
            modules: true,
            ..Default::default()
        },
    )
    .expect_err("cell row in marked frame must be refused");
    let words = err.refusal().expect("refusal words");
    assert!(
        words.contains("thick_oxide") && words.contains("frame"),
        "unexpected cell-in-marked-frame refusal: {words}"
    );
}

#[test]
fn class_view_rules_govern_widths_butted_taps_flared_fingers_and_uncontacted() {
    let tech = gf180_fixture_tech(FixtureOptions::default());

    // 1. Finger narrower than thick_oxide diff.min_width_nm (250 < 300) is refused,
    //    while core allows 250 nm.
    let make_single_nmos = |name: &str, class: &str, w: i64, butted: bool| {
        let m = Module {
            name: name.into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["d".into(), "g".into(), "vss".into()],
                devices: vec![mos_device(
                    &tech,
                    "MN",
                    class,
                    Polarity::NMOS,
                    ["d", "g", "vss", "vss"],
                    w,
                    1,
                )],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let pkg = Package {
            top: name.into(),
            modules: vec![m],
            ..Default::default()
        };
        let mut t = Transistors {
            name: "nmos".into(),
            left: vec!["MN".into()],
            sd: str_val("up"),
            ..Default::default()
        };
        if butted {
            t.butted = bool_val(true);
        }
        let decls = Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![
                    DeclaredRow {
                        row: Some(declared_row::Row::Transistors(Box::new(t))),
                        ..Default::default()
                    },
                    tap_decl("vss", "vss", "", ""),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        (pkg, decls)
    };
    let (pkg_hv_narrow, decls_hv_narrow) = make_single_nmos("hv_narrow", "thick_oxide", 250, false);
    assert!(
        place_decls(
            "hv_narrow",
            &tech,
            &pkg_hv_narrow,
            &decls_hv_narrow,
            &Statements::default(),
            rows_placing::Carried::default(),
        )
        .is_err(),
        "250 nm finger must be refused under thick_oxide (diff min_width 300 nm)"
    );
    let (pkg_core_narrow, decls_core_narrow) = make_single_nmos("core_narrow", "core", 250, false);
    assert!(
        place_decls(
            "core_narrow",
            &tech,
            &pkg_core_narrow,
            &decls_core_narrow,
            &Statements::default(),
            rows_placing::Carried::default(),
        )
        .is_ok(),
        "250 nm finger must pass under core (diff min_width 220 nm)"
    );

    // 2. Butted tap narrower than class view's tap.min_width_nm (400 < 500) is refused.
    let tech_wide_tap = gf180_fixture_tech(FixtureOptions {
        tap_min_width_nm: 500,
        ..Default::default()
    });
    let (pkg_butt, decls_butt) = make_single_nmos("hv_butt_narrow", "thick_oxide", 400, true);
    assert!(
        place_decls(
            "hv_butt_narrow",
            &tech_wide_tap,
            &pkg_butt,
            &decls_butt,
            &Statements::default(),
            rows_placing::Carried::default(),
        )
        .is_err(),
        "400 nm butted tap must be refused when class view's tap min_width is 500 nm"
    );

    // 3. Flared narrow fingers under dualgate (300 nm < min contacted diff 360 nm)
    //    place cleanly using thick_oxide's 330 nm poly-diff neck, pass finish,
    //    and G13 lengthens their end caps without false refusal!
    let DrawnInverter {
        cell: finished_cell,
        ..
    } = draw_and_finish_single_frame_inverter(
        "flared_hv_inv",
        tech.clone(),
        "thick_oxide",
        300,
        300,
        RingMode::Plain,
        false,
    );
    let relaxed_poly_strips: Vec<&Shape> = finished_cell
        .shapes
        .iter()
        .filter(|s| s.layer == "poly" && s.relaxed_strip)
        .collect();
    assert!(
        !relaxed_poly_strips.is_empty(),
        "flared 300 nm thick_oxide gate must receive G13 relaxed end-cap strips"
    );
    assert!(
        finished_cell
            .g13_lines
            .iter()
            .filter(|g| {
                g.kind.as_known() == Some(cell_rust_proto::ledare::RelaxedKind::RELAXED_END_CAP)
                    && g.explanation.as_known()
                        == Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED)
                    && g.why.is_empty()
            })
            .count()
            == 0,
        "no unexplained end_cap findings on flared thick_oxide inverter: {:?}",
        finished_cell.g13_lines
    );

    // 4. Uncontacted series region uses class view's uncontacted_nm (400 vs 260).
    let series_gate_gap = |class: &str| -> i64 {
        let m = Module {
            name: format!("series_{class}"),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "d".into(),
                    "mid".into(),
                    "g1".into(),
                    "g2".into(),
                    "vss".into(),
                ],
                devices: vec![
                    mos_device(
                        &tech,
                        "M1",
                        class,
                        Polarity::NMOS,
                        ["d", "g1", "mid", "vss"],
                        600,
                        1,
                    ),
                    mos_device(
                        &tech,
                        "M2",
                        class,
                        Polarity::NMOS,
                        ["mid", "g2", "vss", "vss"],
                        600,
                        1,
                    ),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let pkg = Package {
            top: m.name.clone(),
            modules: vec![m],
            ..Default::default()
        };
        let decls = Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![
                    DeclaredRow {
                        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                            name: "nmos".into(),
                            left: vec!["M1".into(), "M2".into()],
                            marks: vec!["~".into()],
                            sd: str_val("up"),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    tap_decl("vss", "vss", "", ""),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let out = place_decls(
            &format!("series_{class}"),
            &tech,
            &pkg,
            &decls,
            &Statements::default(),
            rows_placing::Carried::default(),
        )
        .expect("place series");
        let rows = out.placed.rows.as_option().expect("rows");
        let mut channels: Vec<Rect> = rows
            .shapes
            .iter()
            .filter(|s| s.layer == "diff" && s.net.is_empty())
            .map(|s| rect_of(s.rect.as_option()))
            .collect();
        channels.sort_by_key(|r| r.x0);
        assert_eq!(channels.len(), 2);
        channels[1].x0 - channels[0].x1
    };
    assert_eq!(series_gate_gap("core"), 260);
    assert_eq!(series_gate_gap("thick_oxide"), 400);
}

#[test]
fn whole_frames_side_by_side_stand_at_exact_lookup_need_and_base_frames_unchanged() {
    let fixture_tech = gf180_fixture_tech(FixtureOptions::default());
    let shipped_tech = Tech::new(gf180_base_pdk()).expect("shipped gf180mcuD");

    let build_two_frames = |tech: &Tech, tag: &str, left_cls: &str, right_cls: &str| {
        let module = Module {
            name: tag.into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
                port_msg("y1", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("y2", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "a".into(),
                    "y1".into(),
                    "y2".into(),
                    "vdd".into(),
                    "vss".into(),
                ],
                devices: vec![
                    mos_device(
                        tech,
                        "MP1",
                        left_cls,
                        Polarity::PMOS,
                        ["y1", "a", "vdd", "vdd"],
                        800,
                        1,
                    ),
                    mos_device(
                        tech,
                        "MN1",
                        left_cls,
                        Polarity::NMOS,
                        ["y1", "a", "vss", "vss"],
                        600,
                        1,
                    ),
                    mos_device(
                        tech,
                        "MP2",
                        right_cls,
                        Polarity::PMOS,
                        ["y2", "a", "vdd", "vdd"],
                        800,
                        1,
                    ),
                    mos_device(
                        tech,
                        "MN2",
                        right_cls,
                        Polarity::NMOS,
                        ["y2", "a", "vss", "vss"],
                        600,
                        1,
                    ),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let package = Package {
            top: tag.into(),
            modules: vec![module],
            ..Default::default()
        };
        let decls = Declarations {
            frames: vec![
                DeclaredFrame {
                    name: "left".into(),
                    rows: vec![
                        tap_decl("vdd_l", "vdd", "", ""),
                        tx_decl("p_l", &["MP1"], "up"),
                        tx_decl("n_l", &["MN1"], "down"),
                        tap_decl("vss_l", "vss", "", ""),
                    ],
                    ..Default::default()
                },
                DeclaredFrame {
                    name: "right".into(),
                    rows: vec![
                        tap_decl("vdd_r", "vdd", "", ""),
                        tx_decl("p_r", &["MP2"], "up"),
                        tx_decl("n_r", &["MN2"], "down"),
                        tap_decl("vss_r", "vss", "", ""),
                    ],
                    ..Default::default()
                },
            ],
            gaps: Vec::new(),
            align: str_val("bottom"),
            ..Default::default()
        };
        (package, decls)
    };

    // 1. Two core (base) frames side by side: byte-identical to shipped PDK,
    //    and `Frame.device_class` omitted ("").
    let (pkg_cc_ship, decls_cc_ship) = build_two_frames(&shipped_tech, "cc_ship", "core", "core");
    let (pkg_cc_fix, decls_cc_fix) = build_two_frames(&fixture_tech, "cc_fix", "core", "core");
    let out_ship = place_decls(
        "cc_ship",
        &shipped_tech,
        &pkg_cc_ship,
        &decls_cc_ship,
        &Statements::default(),
        rows_placing::Carried::default(),
    )
    .expect("place shipped core+core");
    let out_fix = place_decls(
        "cc_fix",
        &fixture_tech,
        &pkg_cc_fix,
        &decls_cc_fix,
        &Statements::default(),
        rows_placing::Carried::default(),
    )
    .expect("place fixture core+core");
    let rows_ship = out_ship.placed.rows.as_option().expect("ship rows");
    let rows_fix = out_fix.placed.rows.as_option().expect("fix rows");
    assert_eq!(rows_fix.frames[0].device_class, "");
    assert_eq!(rows_fix.frames[1].device_class, "");
    assert_eq!(
        rows_ship.encode_to_vec(),
        rows_fix.encode_to_vec(),
        "two base frames must produce identical placed proto bytes"
    );

    // 2. Thick-oxide beside core, and thick-oxide beside thick-oxide: verify
    //    exact gap matches `facing::facing` largest need (with envelope floor
    //    and grid step), both by native placement and after a real CP-SAT solve.
    for (tag, left_cls, right_cls) in [
        ("hv_beside_core", "thick_oxide", "core"),
        ("hv_beside_hv", "thick_oxide", "thick_oxide"),
    ] {
        let (pkg, decls) = build_two_frames(&fixture_tech, tag, left_cls, right_cls);
        let out = place_decls(
            tag,
            &fixture_tech,
            &pkg,
            &decls,
            &Statements::default(),
            rows_placing::Carried::default(),
        )
        .unwrap_or_else(|e| panic!("{tag}: place failed: {e:?}"));
        let rows_msg = out.placed.rows.as_option().expect("rows");
        assert_eq!(rows_msg.frames[0].device_class, left_cls);
        let expected_right_stored = if right_cls == "core" { "" } else { right_cls };
        assert_eq!(rows_msg.frames[1].device_class, expected_right_stored);

        // Compute the exact largest need from `facing::facing` on the placed frames.
        let (ls, lo, le) = extract_frame_facing_data(rows_msg, &rows_msg.frames[0]);
        let (rs, ro, re) = extract_frame_facing_data(rows_msg, &rows_msg.frames[1]);
        let l_shapes: Vec<spacing::Shape<'_>> = ls
            .iter()
            .map(|(l, r, n)| spacing::Shape {
                layer: l.as_str(),
                rect: *r,
                net: n.as_str(),
            })
            .collect();
        let r_shapes: Vec<spacing::Shape<'_>> = rs
            .iter()
            .map(|(l, r, n)| spacing::Shape {
                layer: l.as_str(),
                rect: *r,
                net: n.as_str(),
            })
            .collect();
        let l_own: Vec<Option<&str>> = lo.iter().map(|o| o.as_deref()).collect();
        let r_own: Vec<Option<&str>> = ro.iter().map(|o| o.as_deref()).collect();
        let f0 = facing_frame_of(rows_msg, &rows_msg.frames[0], &l_shapes, &l_own, &le);
        let f1 = facing_frame_of(rows_msg, &rows_msg.frames[1], &r_shapes, &r_own, &re);
        let pairs = facing::facing(&fixture_tech, LeastRows::default(), &[f0], &f1, -100_000)
            .expect("facing");
        let max_need = pairs
            .iter()
            .filter(|p| p.faces())
            .map(|p| p.need())
            .max()
            .unwrap_or(0);
        let env0 = rect_of(rows_msg.frames[0].envelope.as_option());
        let env1 = rect_of(rows_msg.frames[1].envelope.as_option());
        let env_gap = env1.x0 - env0.x1;
        // As placed, right frame is already shifted to satisfy max_need (so residual
        // need <= 0 and within one grid step of 0 unless envelope floor 0 bound it).
        assert!(
            max_need <= 0,
            "{tag}: placed frames still have positive facing need {max_need}"
        );
        assert!(
            max_need > -fixture_tech.grid() || env_gap == 0,
            "{tag}: frames stand further apart than lookup need (residual={max_need}, env_gap={env_gap})"
        );

        // Now run a real CP-SAT lowering solve (routing only within left frame so
        // the frame gap is free to take its exact lookup least) and verify it
        // keeps the exact same frame gap!
        let mut inputs = Inputs {
            source: Source::Diagram(PathBuf::from(format!("{tag}.stk"))),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: fixture_tech.clone(),
            package: pkg,
            bindings: None,
            children: Children::new([]),
            subcells: Vec::new(),
            declarations: decls,
            statements: Statements::default(),
        };
        let rows_file = std::env::temp_dir().join(format!(
            "draw_mosfet_classes_{}_{}.binpb",
            std::process::id(),
            tag
        ));
        std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
        let mut drawing =
            draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows");
        let _ = std::fs::remove_file(&rows_file);
        // Empty graph: lowering still solves frame positions and row gaps.
        let expanded = Expanded {
            graph: MessageField::some(Graph::default()),
            ..Default::default()
        };
        let diagram_file = std::env::temp_dir().join(format!(
            "draw_mosfet_classes_{}_{}.stk",
            std::process::id(),
            tag
        ));
        std::fs::write(&diagram_file, "").expect("write temp diagram");
        let said = Said {
            block: tag,
            name: "two.stk",
            path: diagram_file.as_os_str(),
            script: false,
        };
        let lowered = draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[])
            .unwrap_or_else(|e| {
                let _ = std::fs::remove_file(&diagram_file);
                panic!("{tag}: lowering failed: {:?}", e.failure)
            });
        let _ = std::fs::remove_file(&diagram_file);
        let solved_gap = lowered.choices.frame_gaps[0].nm;
        assert_eq!(
            solved_gap, env_gap,
            "{tag}: solved frame gap ({solved_gap}) must equal native lookup gap ({env_gap})"
        );
    }
}

#[test]
fn marker_bands_enclose_contributors_reproduce_on_again_and_record_bound_slacks() {
    let tech = gf180_fixture_tech(FixtureOptions::default());
    let annulus_tech = gf180_fixture_tech(FixtureOptions {
        allow_nwell_holes: true,
        ..Default::default()
    });
    let dg = tech.mos_marker("dualgate").expect("dualgate");
    let cap_growth =
        tech.relaxed_end_cap().unwrap().unwrap() - tech.extension("poly", "diff").unwrap();

    let assert_contributors_enclosed = |label: &str, rows_msg: &Rows, band: Rect| {
        for s in &rows_msg.shapes {
            let r = rect_of(s.rect.as_option());
            match s.layer.as_str() {
                "diff" | "tap" => {
                    assert!(
                        r.x0 - band.x0 >= dg.diffusion_enclosure_nm
                            && band.x1 - r.x1 >= dg.diffusion_enclosure_nm
                            && r.y0 - band.y0 >= dg.diffusion_enclosure_nm
                            && band.y1 - r.y1 >= dg.diffusion_enclosure_nm,
                        "{label}: {} {r} not enclosed by {} inside {band}",
                        s.layer,
                        dg.diffusion_enclosure_nm
                    );
                }
                "poly" => {
                    assert!(
                        r.x0 - band.x0 >= dg.poly_enclosure_nm
                            && band.x1 - r.x1 >= dg.poly_enclosure_nm
                            && r.y0 - band.y0 >= dg.poly_enclosure_nm + cap_growth
                            && band.y1 - r.y1 >= dg.poly_enclosure_nm + cap_growth,
                        "{label}: poly {r} not enclosed by {}+{} inside {band}",
                        dg.poly_enclosure_nm,
                        cap_growth
                    );
                }
                "nwell" => {
                    assert!(
                        band.contains(&r),
                        "{label}: nwell {r} not contained in {band}"
                    );
                }
                _ => {}
            }
        }
    };

    for (label, case_tech, mode, nw, pw) in [
        ("plain_hv", &tech, RingMode::Plain, 600, 800),
        ("guard_ring_hv", &tech, RingMode::GuardRing, 1000, 1000),
        (
            "ring_around_ring_hv",
            &tech,
            RingMode::RingAroundRing,
            1000,
            1000,
        ),
        (
            "annulus_ring_hv",
            &annulus_tech,
            RingMode::AnnulusRing,
            1000,
            1000,
        ),
    ] {
        let DrawnInverter {
            pre_rows,
            moved_rows,
            solver_gaps,
            cell: finished_cell,
            slacks,
            ..
        } = draw_and_finish_single_frame_inverter(
            label,
            case_tech.clone(),
            "thick_oxide",
            nw,
            pw,
            mode,
            true,
        );

        // Record & assert positive slack on every marker bound.
        eprintln!("=== {label} marker_bounds ({} bounds) ===", slacks.len());
        for (lower, upper, least, actual, slack) in &slacks {
            eprintln!(
                "  {lower} -> {upper}: least={least} nm, actual={actual} nm, slack={slack} nm"
            );
            assert!(
                *slack >= 0,
                "{label}: bound {lower}->{upper} broken (slack={slack})"
            );
        }

        // Confirm Setter::Second n-well annulus was genuinely drawn for annulus_ring_hv.
        if matches!(mode, RingMode::AnnulusRing) {
            let nwell_count = pre_rows
                .shapes
                .iter()
                .filter(|s| s.layer == "nwell")
                .count();
            assert!(
                nwell_count >= 4,
                "annulus_ring_hv must draw the Setter::Second n-well annulus (>= 4 rects, got {nwell_count})"
            );
        }

        // Verify pre-solve band encloses every contributor.
        let pre_band_idx = pre_rows
            .shapes
            .iter()
            .position(|s| s.layer == "dualgate")
            .expect("pre-solve dualgate band");
        let pre_band = rect_of(pre_rows.shapes[pre_band_idx].rect.as_option());
        assert_contributors_enclosed(&format!("{label} pre-solve"), &pre_rows, pre_band);

        // Verify the CP-SAT lowering solver genuinely moved rows unevenly and
        // triggered `Again` re-placement!
        let again_rows = moved_rows.unwrap_or_else(|| {
            panic!("{label}: expected solver to move rows and trigger Again re-placement")
        });
        assert_eq!(
            solver_gaps.len(),
            pre_rows.rows.len() - 1,
            "{label}: solver gap count matches row pairs"
        );
        let pre_gaps: Vec<i64> = pre_rows
            .rows
            .windows(2)
            .map(|w| rect_of(w[0].envelope.as_option()).y0 - rect_of(w[1].envelope.as_option()).y1)
            .collect();
        let deltas: Vec<i64> = solver_gaps
            .iter()
            .zip(&pre_gaps)
            .map(|((_, _, solved), &initial)| solved - initial)
            .collect();
        let unique_deltas: BTreeSet<i64> = deltas.iter().copied().collect();
        assert!(
            deltas.iter().any(|&d| d > 0) && unique_deltas.len() >= 2,
            "{label}: solver must widen rows unevenly (pre_gaps={pre_gaps:?}, solver_gaps={solver_gaps:?}, deltas={deltas:?})"
        );

        // Compute the solver's row offsets purely from pre-solve row envelopes
        // and the solver's chosen `solver_gaps` (independently of `Again`), then
        // project the pre-solve band edge records at those solver offsets and
        // assert exact equality with the band `Again` actually drew!
        let local_env: HashMap<&str, (i64, i64)> = pre_rows
            .rows
            .iter()
            .map(|r| {
                let env = rect_of(r.envelope.as_option());
                (r.name.as_str(), (env.y0 - r.offset, env.y1 - r.offset))
            })
            .collect();
        let bottom_row = pre_rows.rows.last().expect("bottom row");
        let mut solver_offsets: HashMap<&str, i64> = HashMap::new();
        solver_offsets.insert(bottom_row.name.as_str(), bottom_row.offset);
        for (upper, lower, gap_nm) in solver_gaps.iter().rev() {
            let lo_off = solver_offsets[lower.as_str()];
            let lo_top = local_env[lower.as_str()].1;
            let hi_bot = local_env[upper.as_str()].0;
            solver_offsets.insert(upper.as_str(), lo_off + lo_top + gap_nm - hi_bot);
        }

        let pre_band_edge = pre_rows
            .edges
            .iter()
            .find(|e| e.shape as usize == pre_band_idx)
            .expect("pre-solve band edges");
        let bot_e = pre_band_edge.bottom.as_option().expect("bottom edge");
        let top_e = pre_band_edge.top.as_option().expect("top edge");
        if matches!(mode, RingMode::AnnulusRing) {
            assert_eq!(
                bot_e.row, "outer_bot",
                "annulus band bottom set by Setter::Second"
            );
            assert_eq!(
                top_e.row, "outer_top",
                "annulus band top set by Setter::Second"
            );
        }
        let projected_band = Rect::new(
            pre_band.x0,
            solver_offsets[bot_e.row.as_str()] + bot_e.above,
            pre_band.x1,
            solver_offsets[top_e.row.as_str()] + top_e.above,
        );
        let again_band = rect_of(
            again_rows
                .shapes
                .iter()
                .find(|s| s.layer == "dualgate")
                .expect("Again dualgate band")
                .rect
                .as_option(),
        );
        assert_eq!(
            again_band, projected_band,
            "{label}: band drawn by Again must equal pre-solve edge projection at solver offsets"
        );
        // Recheck ALL contributors in Again's solved placement against the band!
        assert_contributors_enclosed(&format!("{label} solved Again"), &again_rows, again_band);

        // Finished cell passes mos_markers directly too.
        let flat: Vec<spacing::Shape<'_>> = finished_cell
            .shapes
            .iter()
            .map(|s| spacing::Shape {
                layer: s.layer.as_str(),
                rect: rect_of(s.rect.as_option()),
                net: s.net.as_str(),
            })
            .collect();
        assert_eq!(
            mos_markers::problems(case_tech, &flat).unwrap(),
            Vec::<String>::new()
        );
    }
}

#[test]
fn placement_refuses_frame_when_large_poly_enclosure_breaks_bound() {
    // Large poly_enclosure_nm (2000 nm) causes nmos's poly to break bottom tap
    // row's band edge as stacked.
    let tech = gf180_fixture_tech(FixtureOptions {
        poly_enclosure_nm: 2000,
        ..Default::default()
    });
    let module = Module {
        name: "bound_broken".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".into(), "g".into(), "vss".into()],
            devices: vec![mos_device(
                &tech,
                "MN",
                "thick_oxide",
                Polarity::NMOS,
                ["d", "g", "vss", "vss"],
                600,
                1,
            )],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "bound_broken".into(),
        modules: vec![module],
        ..Default::default()
    };
    let decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                tx_decl("nmos", &["MN"], "up"),
                tap_decl("vss", "vss", "", ""),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = place_decls(
        "bound_broken",
        &tech,
        &pkg,
        &decls,
        &Statements::default(),
        rows_placing::Carried::default(),
    )
    .expect_err("large poly enclosure must refuse frame breaking bottom band edge");
    let words = err.refusal().expect("refusal words");
    assert!(
        words.contains("nmos") && words.contains("poly") && words.contains("dualgate"),
        "expected refusal naming row and poly shape, got: {words}"
    );
}

#[test]
fn shape_inside_band_held_to_no_outside_space_and_end_caps_behave_correctly() {
    let tech = gf180_fixture_tech(FixtureOptions::default());
    let dg = tech.mos_marker("dualgate").expect("dualgate");

    // 1. Stepped shared region drawn by rows (two contactable thick_oxide fingers
    //    of nearly the same width: 700 nm and 760 nm sharing diffusion) + PMOS
    //    whose nwell sits flush with dualgate (0 < 240 nm outside space) and
    //    poly end cap at 220 nm (< 240 nm outside space).
    let module = Module {
        name: "stepped_hv".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("b", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".into(),
                "b".into(),
                "y".into(),
                "vdd".into(),
                "vss".into(),
            ],
            devices: vec![
                mos_device(
                    &tech,
                    "MN1",
                    "thick_oxide",
                    Polarity::NMOS,
                    ["y", "a", "vss", "vss"],
                    700,
                    1,
                ),
                mos_device(
                    &tech,
                    "MN2",
                    "thick_oxide",
                    Polarity::NMOS,
                    ["y", "b", "vss", "vss"],
                    760,
                    1,
                ),
                mos_device(
                    &tech,
                    "MP",
                    "thick_oxide",
                    Polarity::PMOS,
                    ["y", "a", "vdd", "vdd"],
                    800,
                    1,
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "stepped_hv".into(),
        modules: vec![module],
        ..Default::default()
    };
    let decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                tap_decl("vdd", "vdd", "", ""),
                tx_decl("pmos", &["MP"], "down"),
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "nmos".into(),
                        left: vec!["MN1".into(), "MN2".into()],
                        marks: vec![".".into()],
                        sd: str_val("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                tap_decl("vss", "vss", "", ""),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let statements = Statements {
        statements: vec![Statement {
            kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
                nets: vec!["vdd".into(), "vss".into()],
                why: Some(SINGLE_CUTS_WHY.into()),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let outcome = place_decls(
        "stepped_hv",
        &tech,
        &pkg,
        &decls,
        &statements,
        rows_placing::Carried::default(),
    )
    .expect("place stepped hv");
    let rows_msg = outcome.placed.rows.as_option().expect("rows");

    // Verify nwell sits flush with dualgate (distance 0 < 240 nm outside space).
    let band = rect_of(
        rows_msg
            .shapes
            .iter()
            .find(|s| s.layer == "dualgate")
            .expect("band")
            .rect
            .as_option(),
    );
    let nwell = rect_of(
        rows_msg
            .shapes
            .iter()
            .find(|s| s.layer == "nwell")
            .expect("nwell")
            .rect
            .as_option(),
    );
    assert!(
        nwell.y1 == band.y1 || nwell.x0 == band.x0 || nwell.x1 == band.x1,
        "nwell {nwell} should be flush with dualgate band {band} on at least one side"
    );

    // Run end_caps + end_cap_findings + mos_markers directly on the placed rows
    // (pure geometry, verifying BOTH fingers of the stepped shared region get
    // their end caps lengthened and keep poly_enclosure_nm inside dualgate!).
    let placed_kept: Vec<Kept> = rows_msg
        .shapes
        .iter()
        .map(|s| Kept {
            layer: s.layer.clone(),
            rect: rect_of(s.rect.as_option()),
            net: s.net.clone(),
            relaxed_strip: false,
        })
        .collect();
    let gates: Vec<Kept> = placed_kept
        .iter()
        .filter(|s| s.layer == "poly")
        .cloned()
        .collect();
    let bbox = Rect::bounding(placed_kept.iter().map(|s| s.rect))
        .expect("bbox")
        .grown(5000, 5000)
        .expect("grown");
    let room = Room {
        bbox,
        least: LeastRows::default(),
        pins: Vec::new(),
        abutting: Vec::new(),
        allowed: Vec::new(),
        checked_abutment: None,
        separations: Vec::new(),
        keep_off: Vec::new(),
        capacitor_bases: Default::default(),
        allow_min_space: Vec::new(),
        deck_plates: Default::default(),
        plate_metal: Default::default(),
        wide_metal: Default::default(),
        checked_sites: Vec::new(),
    };
    let caps = relaxed_caps::end_caps(
        &tech,
        &tech,
        &room,
        &gates,
        &placed_kept,
        &HashMap::new(),
        &[],
        &[],
    )
    .expect("end_caps");
    // Both MN1 (net "a") and MN2 (net "b") in the stepped shared region must be
    // lengthened!
    let lengthened_nets: BTreeSet<&str> = caps
        .iter()
        .filter(|c| c.strip.is_some())
        .map(|c| gates[c.gate].net.as_str())
        .collect();
    assert!(
        lengthened_nets.contains("a") && lengthened_nets.contains("b"),
        "both gates of stepped shared region must be lengthened; caps={caps:?}"
    );
    let mut finished = placed_kept.clone();
    for c in &caps {
        if let Some(strip) = &c.strip {
            // Lengthened cap must still keep poly_enclosure_nm inside dualgate!
            assert!(
                strip.rect.y0 - band.y0 >= dg.poly_enclosure_nm
                    && band.y1 - strip.rect.y1 >= dg.poly_enclosure_nm,
                "lengthened cap {:?} breaks poly_enclosure_nm {} inside {band}",
                strip.rect,
                dg.poly_enclosure_nm
            );
            finished.push(strip.clone());
        }
    }
    let cap_outcomes: Vec<(Kept, String, String)> = caps
        .iter()
        .map(|c| (gates[c.gate].clone(), c.end.to_string(), c.why.clone()))
        .collect();
    let findings =
        relaxed_caps::end_cap_findings(&tech, &tech, &room, &gates, &finished, &cap_outcomes, &[])
            .expect("end_cap_findings");
    assert_eq!(findings, Vec::new(), "no end_cap_findings expected");
    let flat_finished: Vec<spacing::Shape<'_>> = finished
        .iter()
        .map(|s| spacing::Shape {
            layer: s.layer.as_str(),
            rect: s.rect,
            net: s.net.as_str(),
        })
        .collect();
    assert_eq!(
        mos_markers::problems(&tech, &flat_finished).unwrap(),
        Vec::<String>::new(),
        "finished shapes inside band (including flush nwell and lengthened caps) pass mos_markers"
    );

    // 2. Placed-shape step shoulder nearer than view's poly-diff space (330 nm):
    //    narrow gate's top cap stays unlengthened and is NOT faulted.
    let dg_band = Kept {
        layer: "dualgate".into(),
        rect: Rect::new(-1000, -1000, 3000, 2000),
        net: String::new(),
        relaxed_strip: false,
    };
    let narrow_diff = Kept {
        layer: "diff".into(),
        rect: Rect::new(0, 0, 1500, 400),
        net: "s".into(),
        relaxed_strip: false,
    };
    // Wide shoulder ends at x = 700, y in [0, 900]; narrow gate at x in [950, 1230]
    // stands 250 nm from the shoulder (< 330 nm drawn poly-diff space under dualgate).
    let wide_diff = Kept {
        layer: "diff".into(),
        rect: Rect::new(0, 0, 700, 900),
        net: "s".into(),
        relaxed_strip: false,
    };
    let narrow_gate = Kept {
        layer: "poly".into(),
        rect: Rect::new(950, -220, 1230, 620),
        net: "g".into(),
        relaxed_strip: false,
    };
    let shoulder_shapes = vec![dg_band.clone(), narrow_diff, wide_diff, narrow_gate.clone()];
    let shoulder_room = Room {
        bbox: Rect::new(-2000, -2000, 4000, 3000),
        ..room.clone()
    };
    let caps_shoulder = relaxed_caps::end_caps(
        &tech,
        &tech,
        &shoulder_room,
        std::slice::from_ref(&narrow_gate),
        &shoulder_shapes,
        &HashMap::new(),
        &[],
        &[],
    )
    .expect("shoulder end_caps");
    let top_cap = caps_shoulder
        .iter()
        .find(|c| c.end == "high")
        .expect("high cap candidate");
    assert!(
        top_cap.strip.is_none(),
        "narrow gate cap facing closer step shoulder must stay unlengthened: {top_cap:?}"
    );
    let mut shoulder_finished = shoulder_shapes.clone();
    for c in &caps_shoulder {
        if let Some(strip) = &c.strip {
            shoulder_finished.push(strip.clone());
        }
    }
    let shoulder_outcomes: Vec<(Kept, String, String)> = caps_shoulder
        .iter()
        .map(|c| (narrow_gate.clone(), c.end.to_string(), c.why.clone()))
        .collect();
    assert_eq!(
        relaxed_caps::end_cap_findings(
            &tech,
            &tech,
            &shoulder_room,
            std::slice::from_ref(&narrow_gate),
            &shoulder_finished,
            &shoulder_outcomes,
            &[],
        )
        .expect("shoulder findings")
        .into_iter()
        .filter(|f| f.explained == relaxed_room::Explained::Unexplained)
        .collect::<Vec<_>>(),
        Vec::new(),
        "blocked cap must not produce unexplained finding"
    );

    // 3. Base (core) gate whose top end cap would grow within 240 nm of a
    //    neighbouring dualgate band is stopped short of it and not faulted.
    let core_diff = Kept {
        layer: "diff".into(),
        rect: Rect::new(0, 0, 1200, 500),
        net: "s".into(),
        relaxed_strip: false,
    };
    // Gate top is at y = 500 + 220 = 720; relaxed strip would reach y = 745.
    // Neighbouring dualgate starts at y = 720 + 240 = 960 (at exact 240 nm
    // from placed gate, so growing to 745 leaves 215 < 240 nm -> must stop!).
    let core_gate = Kept {
        layer: "poly".into(),
        rect: Rect::new(460, -220, 740, 720),
        net: "g".into(),
        relaxed_strip: false,
    };
    let neighbour_band = Kept {
        layer: "dualgate".into(),
        rect: Rect::new(-500, 960, 1700, 2000),
        net: String::new(),
        relaxed_strip: false,
    };
    let core_shapes = vec![core_diff, core_gate.clone(), neighbour_band];
    let caps_core = relaxed_caps::end_caps(
        &tech,
        &tech,
        &shoulder_room,
        std::slice::from_ref(&core_gate),
        &core_shapes,
        &HashMap::new(),
        &[],
        &[],
    )
    .expect("core near band end_caps");
    let high_core = caps_core
        .iter()
        .find(|c| c.end == "high")
        .expect("high core cap");
    assert!(
        high_core.strip.is_none(),
        "core gate cap growing within 240 nm of neighbouring dualgate must stop: {high_core:?}"
    );
    let low_core = caps_core
        .iter()
        .find(|c| c.end == "low")
        .expect("low core cap");
    assert!(
        low_core.strip.is_some(),
        "core gate's opposite free end away from band must lengthen"
    );
    let mut core_finished = core_shapes.clone();
    if let Some(strip) = &low_core.strip {
        core_finished.push(strip.clone());
    }
    let core_outcomes: Vec<(Kept, String, String)> = caps_core
        .iter()
        .map(|c| (core_gate.clone(), c.end.to_string(), c.why.clone()))
        .collect();
    assert_eq!(
        relaxed_caps::end_cap_findings(
            &tech,
            &tech,
            &shoulder_room,
            std::slice::from_ref(&core_gate),
            &core_finished,
            &core_outcomes,
            &[],
        )
        .expect("core findings"),
        Vec::new(),
        "core gate stopped by band must not be faulted by end_cap_findings"
    );
}

#[test]
fn finish_refuses_band_crossing_nwell_and_incompatible_bands_over_empty_space() {
    let tech = gf180_fixture_tech(FixtureOptions::default());

    // Start from a passing thick_oxide inverter, then mutate shapes and re-run
    // `draw_finishing::checked`.
    let DrawnInverter {
        drawing: mut drawing1,
        inputs: mut inputs1,
        ..
    } = draw_and_finish_single_frame_inverter(
        "cross_nwell_check",
        tech.clone(),
        "thick_oxide",
        600,
        800,
        RingMode::Plain,
        false,
    );
    // Shift dualgate band right by 500 nm so it crosses the nwell's left edge.
    let dg_shape = drawing1
        .cell
        .shapes
        .iter_mut()
        .find(|s| s.layer == "dualgate")
        .expect("dualgate");
    let r = dg_shape.rect.get_or_insert_default();
    r.x0 += 500;
    r.x1 += 500;
    let (checked, failure) = draw_finishing::checked(&mut drawing1, &mut inputs1);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse", "crossing nwell must refuse");
    let refusal = checked.refusal.expect("refusal text");
    assert!(
        refusal.contains("nwell") && refusal.contains("crosses"),
        "expected nwell crossing refusal, got: {refusal}"
    );

    // Two incompatible bands (mark_a and mark_c) overlapping over empty space
    // (far from all transistors, covering no diff, poly, or nwell).
    let DrawnInverter {
        drawing: mut drawing2,
        inputs: mut inputs2,
        ..
    } = draw_and_finish_single_frame_inverter(
        "incompat_empty_check",
        tech,
        "core",
        600,
        800,
        RingMode::Plain,
        false,
    );
    drawing2.cell.shapes.push(Shape {
        layer: "mark_a".into(),
        rect: rect_msg(Rect::new(50_000, 50_000, 52_000, 52_000)),
        source: EnumValue::from(ShapeSource::GENERATED),
        ..Default::default()
    });
    drawing2.cell.shapes.push(Shape {
        layer: "mark_c".into(),
        rect: rect_msg(Rect::new(51_000, 50_000, 53_000, 52_000)),
        source: EnumValue::from(ShapeSource::GENERATED),
        ..Default::default()
    });
    let (checked2, failure2) = draw_finishing::checked(&mut drawing2, &mut inputs2);
    assert!(failure2.is_none(), "unexpected failure: {failure2:?}");
    assert_eq!(
        checked2.terminal, "refuse",
        "incompatible overlapping bands over empty space must refuse"
    );
    let refusal2 = checked2.refusal.expect("refusal text");
    assert!(
        refusal2.contains("incompatible")
            && refusal2.contains("mark_a")
            && refusal2.contains("mark_c"),
        "expected incompatible marker refusal, got: {refusal2}"
    );
}

#[test]
fn classes_that_share_markers_pass_all_eight_acceptance_scenarios() {
    let tech = gf180_fixture_tech(FixtureOptions::default());

    // Local clone with `class_b` ([mark_b]) added ONLY for direct single-marker
    // baseline comparisons against `class_ab` (main `tech` intentionally omits
    // `{mark_b}` so Bullet 5 tests refusal of a gate under mark_b alone).
    let tech_with_b = {
        let mut pdk = tech.pdk().clone();
        let template = pdk
            .device_classes
            .iter()
            .find(|d| d.name == "class_a")
            .expect("class_a")
            .clone();
        let mut dev_b = template;
        dev_b.name = "class_b".into();
        pdk.device_classes.push(dev_b);
        if let Some(tap_distance::Answer::Limits(limits)) = &mut pdk
            .signoff
            .get_or_insert_default()
            .tap_distance
            .get_or_insert_default()
            .answer
        {
            let a_rules: Vec<_> = limits
                .rules
                .iter()
                .filter(|r| r.device_class == "class_a")
                .cloned()
                .collect();
            for r in a_rules {
                let mut cloned = r;
                cloned.device_class = "class_b".into();
                limits.rules.push(cloned);
            }
        }
        pdk.layout
            .get_or_insert_default()
            .mos_classes
            .push(MosClassLayout {
                device_class: "class_b".into(),
                markers: vec!["mark_b".into()],
                ..Default::default()
            });
        Tech::new(pdk).expect("valid tech_with_b")
    };

    // --- Bullet 1: class_ab draws two crossing bands (mark_a wider, mark_b taller),
    //     rows use max(A, B) figures (distinguished from A alone AND from B alone by
    //     measured row dimensions: diff-to-tap 900 nm from mark_a AND uncontacted
    //     gate-to-gate 420 nm from mark_b), solved & finishes! ---
    let place_standalone =
        |use_tech: &Tech, tag: &str, cls: &str| -> (Rows, Package, Declarations) {
            let m = Module {
                name: tag.into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec![
                        "dn".into(),
                        "mid".into(),
                        "gn1".into(),
                        "gn2".into(),
                        "sn".into(),
                        "dp".into(),
                        "gp".into(),
                        "sp".into(),
                        "vdd".into(),
                        "vss".into(),
                    ],
                    devices: vec![
                        mos_device(
                            use_tech,
                            "MN1",
                            cls,
                            Polarity::NMOS,
                            ["dn", "gn1", "mid", "vss"],
                            1000,
                            1,
                        ),
                        mos_device(
                            use_tech,
                            "MN2",
                            cls,
                            Polarity::NMOS,
                            ["mid", "gn2", "sn", "vss"],
                            1000,
                            1,
                        ),
                        mos_device(
                            use_tech,
                            "MP",
                            cls,
                            Polarity::PMOS,
                            ["dp", "gp", "sp", "vdd"],
                            1000,
                            1,
                        ),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let pkg = Package {
                top: tag.into(),
                modules: vec![m],
                ..Default::default()
            };
            let decls = Declarations {
                frames: vec![DeclaredFrame {
                    rows: vec![
                        tx_decl("pmos", &["MP"], "down"),
                        tap_decl("vdd", "vdd", "", ""),
                        tap_decl("vss", "vss", "", ""),
                        DeclaredRow {
                            row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                                name: "nmos".into(),
                                left: vec!["MN1".into(), "MN2".into()],
                                marks: vec!["~".into()],
                                sd: str_val("up"),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let out = place_decls(
                tag,
                use_tech,
                &pkg,
                &decls,
                &Statements::default(),
                rows_placing::Carried::default(),
            )
            .unwrap_or_else(|e| panic!("{tag}: place failed: {e:?}"));
            (
                out.placed.rows.as_option().expect("rows").clone(),
                pkg,
                decls,
            )
        };
    let measure_row_dims = |rows_msg: &Rows| -> (i64, i64) {
        let vss_tap_bot = rows_msg
            .shapes
            .iter()
            .filter(|s| s.layer == "tap" && s.net == "vss")
            .map(|s| rect_of(s.rect.as_option()).y0)
            .min()
            .expect("vss tap");
        let nmos_diffs: Vec<Rect> = rows_msg
            .shapes
            .iter()
            .filter(|s| s.layer == "diff")
            .map(|s| rect_of(s.rect.as_option()))
            .filter(|r| r.y1 <= vss_tap_bot)
            .collect();
        let nmos_diff_top = nmos_diffs.iter().map(|r| r.y1).max().expect("nmos diff");
        // 1. Uncontacted gate-to-gate spacing in `nmos` (the gate fingers over nmos diff).
        let mut nmos_gates: Vec<Rect> = rows_msg
            .shapes
            .iter()
            .filter(|s| s.layer == "poly" && matches!(s.net.as_str(), "gn1" | "gn2"))
            .map(|s| rect_of(s.rect.as_option()))
            .filter(|p| {
                nmos_diffs
                    .iter()
                    .any(|d| p.x0 < d.x1 && p.x1 > d.x0 && p.y0 < d.y1 && p.y1 > d.y0)
            })
            .collect();
        nmos_gates.sort_by_key(|r| r.x0);
        assert_eq!(nmos_gates.len(), 2, "expected 2 nmos gate fingers");
        let uncontacted_gap = nmos_gates[1].x0 - nmos_gates[0].x1;
        // 2. Vertical diff-to-tap spacing between `nmos` diff and `vss` tap.
        (uncontacted_gap, vss_tap_bot - nmos_diff_top)
    };
    let (a_only_rows, _, _) = place_standalone(&tech, "class_a_only", "class_a");
    let (b_only_rows, _, _) = place_standalone(&tech_with_b, "class_b_only", "class_b");
    let (ab_rows, ab_pkg, ab_decls) = place_standalone(&tech, "class_ab_crossing", "class_ab");
    let (uncon_a, dt_a) = measure_row_dims(&a_only_rows);
    let (uncon_b, dt_b) = measure_row_dims(&b_only_rows);
    let (uncon_ab, dt_ab) = measure_row_dims(&ab_rows);
    assert_eq!(uncon_a, 360, "class_a uncontacted_nm must be 360");
    assert_eq!(uncon_b, 420, "class_b uncontacted_nm must be 420");
    assert_eq!(
        uncon_ab, 420,
        "class_ab uncontacted_nm must equal max(360, 420) = 420 (distinguishing from class_a alone)"
    );
    assert!(
        dt_b < 900,
        "class_b diff-to-tap ({dt_b}) must be below mark_a's 900 nm"
    );
    assert_eq!(dt_a, 900, "class_a diff-to-tap must be 900 nm");
    assert_eq!(
        dt_ab, 900,
        "class_ab diff-to-tap must equal max(900, base) = 900 (distinguishing from class_b alone)"
    );
    let mut ab_inputs = Inputs {
        source: Source::Diagram(PathBuf::from("class_ab_crossing.stk")),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech: tech.clone(),
        package: ab_pkg,
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations: ab_decls,
        statements: Statements::default(),
    };
    let ab_rows_file = std::env::temp_dir().join(format!(
        "draw_mosfet_classes_{}_ab.binpb",
        std::process::id()
    ));
    std::fs::write(&ab_rows_file, ab_rows.encode_to_vec()).expect("write ab rows");
    let mut ab_drawing = draw_rows::placed(
        "class_ab_crossing",
        ab_rows_file.as_os_str(),
        &mut ab_inputs,
    )
    .expect("draw_rows ab");
    let _ = std::fs::remove_file(&ab_rows_file);
    let ab_diag =
        std::env::temp_dir().join(format!("draw_mosfet_classes_{}_ab.stk", std::process::id()));
    std::fs::write(&ab_diag, "").expect("write ab diag");
    let ab_expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };
    let ab_said = Said {
        block: "class_ab_crossing",
        name: "ab.stk",
        path: ab_diag.as_os_str(),
        script: false,
    };
    let ab_lowered =
        draw_lowering::lowered(&mut ab_drawing, &ab_inputs, &ab_expanded, &ab_said, &[])
            .unwrap_or_else(|e| panic!("class_ab lowering failed: {:?}", e.failure));
    draw_lowering::applied::applied(
        &mut ab_drawing,
        &ab_inputs,
        &ab_lowered.result,
        ab_lowered.moved,
        &ab_lowered.choices,
    )
    .unwrap_or_else(|e| panic!("class_ab apply failed: {:?}", e.failure));
    let _ = std::fs::remove_file(&ab_diag);
    let (ab_checked, ab_fail) = draw_finishing::checked(&mut ab_drawing, &mut ab_inputs);
    assert!(ab_fail.is_none(), "class_ab finish failure: {ab_fail:?}");
    assert_eq!(
        ab_checked.terminal, "freeze",
        "class_ab finish refusal: {:?}",
        ab_checked.refusal
    );
    let ab_cell = ab_drawing.cell.clone();
    let band_a = rect_of(
        ab_rows
            .shapes
            .iter()
            .find(|s| s.layer == "mark_a")
            .expect("mark_a band")
            .rect
            .as_option(),
    );
    let band_b = rect_of(
        ab_rows
            .shapes
            .iter()
            .find(|s| s.layer == "mark_b")
            .expect("mark_b band")
            .rect
            .as_option(),
    );
    // mark_a has diffusion_enclosure 500 > 200 -> wider horizontally!
    // mark_b has poly_enclosure 500 > 150 -> taller vertically!
    // Verify genuine crossing (neither contains the other).
    assert!(
        band_a.x0 < band_b.x0 && band_b.x1 < band_a.x1,
        "mark_a ({band_a}) must be wider than mark_b ({band_b})"
    );
    assert!(
        !band_a.contains(&band_b) && !band_b.contains(&band_a),
        "mark_a ({band_a}) and mark_b ({band_b}) outlines must cross"
    );
    assert!(ab_cell.shapes.iter().any(|s| s.layer == "mark_a"));
    assert!(ab_cell.shapes.iter().any(|s| s.layer == "mark_b"));

    // --- Helper for two single-transistor frames side by side ---
    let place_pair = |tag: &str, cls_l: &str, cls_r: &str| -> (Rows, Package, Declarations) {
        let m = Module {
            name: tag.into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "d1".into(),
                    "d2".into(),
                    "g".into(),
                    "vdd".into(),
                    "vss".into(),
                ],
                devices: vec![
                    mos_device(
                        &tech,
                        "MP1",
                        cls_l,
                        Polarity::PMOS,
                        ["d1", "g", "vdd", "vdd"],
                        600,
                        1,
                    ),
                    mos_device(
                        &tech,
                        "MN1",
                        cls_l,
                        Polarity::NMOS,
                        ["d1", "g", "vss", "vss"],
                        600,
                        1,
                    ),
                    mos_device(
                        &tech,
                        "MP2",
                        cls_r,
                        Polarity::PMOS,
                        ["d2", "g", "vdd", "vdd"],
                        600,
                        1,
                    ),
                    mos_device(
                        &tech,
                        "MN2",
                        cls_r,
                        Polarity::NMOS,
                        ["d2", "g", "vss", "vss"],
                        600,
                        1,
                    ),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let pkg = Package {
            top: tag.into(),
            modules: vec![m],
            ..Default::default()
        };
        let decls = Declarations {
            frames: vec![
                DeclaredFrame {
                    name: "f0".into(),
                    rows: vec![
                        tap_decl("vdd0", "vdd", "", ""),
                        tx_decl("p0", &["MP1"], "up"),
                        tx_decl("n0", &["MN1"], "down"),
                        tap_decl("vss0", "vss", "", ""),
                    ],
                    ..Default::default()
                },
                DeclaredFrame {
                    name: "f1".into(),
                    rows: vec![
                        tap_decl("vdd1", "vdd", "", ""),
                        tx_decl("p1", &["MP2"], "up"),
                        tx_decl("n1", &["MN2"], "down"),
                        tap_decl("vss1", "vss", "", ""),
                    ],
                    ..Default::default()
                },
            ],
            gaps: Vec::new(),
            align: str_val("bottom"),
            ..Default::default()
        };
        let out = place_decls(
            tag,
            &tech,
            &pkg,
            &decls,
            &Statements::default(),
            rows_placing::Carried::default(),
        )
        .unwrap_or_else(|e| panic!("{tag}: place failed: {e:?}"));
        (
            out.placed.rows.as_option().expect("rows").clone(),
            pkg,
            decls,
        )
    };

    // --- Bullet 2: class_a beside class_ab keeps mark_a's space (400) between
    //     their mark_a bands and each frame's shapes keep each other's outside spaces ---
    let (a_ab, _, _) = place_pair("a_beside_ab", "class_a", "class_ab");
    let f0_a = rect_of(
        a_ab.frames[0]
            .shapes
            .iter()
            .find(|s| s.layer == "mark_a")
            .unwrap()
            .rect
            .as_option(),
    );
    let f1_a = rect_of(
        a_ab.frames[1]
            .shapes
            .iter()
            .find(|s| s.layer == "mark_a")
            .unwrap()
            .rect
            .as_option(),
    );
    assert!(
        f1_a.x0 - f0_a.x1 >= 400,
        "mark_a bands must keep 400 nm: {f0_a} vs {f1_a}"
    );
    let flat_a_ab: Vec<spacing::Shape<'_>> = a_ab
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: s.layer.as_str(),
            rect: rect_of(s.rect.as_option()),
            net: s.net.as_str(),
        })
        .collect();
    assert_eq!(
        mos_markers::problems(&tech, &flat_a_ab).unwrap(),
        Vec::<String>::new()
    );

    // --- Bullet 3: class_c beside class_a (explicit outside 800) and beside
    //     class_ab (mark_b-mark_c default max(500, 600) = 600, mark_a-mark_c 800):
    //     held alike by facing, seams::space, and mos_markers (exact passes, -5 nm fails). ---
    for (m1, m2, expected) in [("mark_a", "mark_c", 800_i64), ("mark_b", "mark_c", 600_i64)] {
        let present: BTreeSet<&str> = [m1, m2].into_iter().collect();
        assert_eq!(
            rows::seams::space(&tech, LeastRows::default(), m1, m2, &present).unwrap(),
            expected
        );
        let at_exact = vec![
            spacing::Shape {
                layer: m1,
                rect: Rect::new(0, 0, 1000, 1000),
                net: "",
            },
            spacing::Shape {
                layer: m2,
                rect: Rect::new(1000 + expected, 0, 2000 + expected, 1000),
                net: "",
            },
        ];
        assert_eq!(
            mos_markers::problems(&tech, &at_exact).unwrap(),
            Vec::<String>::new()
        );
        let short_by_grid = vec![
            spacing::Shape {
                layer: m1,
                rect: Rect::new(0, 0, 1000, 1000),
                net: "",
            },
            spacing::Shape {
                layer: m2,
                rect: Rect::new(1000 + expected - 5, 0, 2000 + expected - 5, 1000),
                net: "",
            },
        ];
        assert!(
            !mos_markers::problems(&tech, &short_by_grid)
                .unwrap()
                .is_empty(),
            "{m1}-{m2} at {} nm must fail mos_markers",
            expected - 5
        );
        // Seam clearance moves them out by 5 nm when 1 grid step short.
        let left_s = vec![devices::Shape::new(m1, Rect::new(0, 0, 1000, 1000), "")];
        let right_s = vec![devices::Shape::new(
            m2,
            Rect::new(1000 + expected - 5, 0, 2000 + expected - 5, 1000),
            "",
        )];
        assert_eq!(
            rows::seams::clearance(&tech, LeastRows::default(), &left_s, &right_s).unwrap(),
            5
        );
        // Facing asks exact `expected` space.
        let r0 = Rect::new(0, 0, 1000, 1000);
        let r1 = Rect::new(1000 + expected - 5, 0, 2000 + expected - 5, 1000);
        let lf = FacingFrame {
            rows: vec![FacingRow {
                name: "r0",
                offset: 0,
                envelope: r0,
                clearance: 0,
                cells: false,
            }],
            shapes: vec![spacing::Shape {
                layer: m1,
                rect: r0,
                net: "",
            }],
            owners: vec![None],
            edges: vec![Some((("r0".into(), 0), ("r0".into(), 1000)))],
            groups: Vec::new(),
            device_class: Some(if m1 == "mark_a" {
                "class_a"
            } else {
                "class_ab"
            }),
            mixed: None,
        };
        let rf = FacingFrame {
            rows: vec![FacingRow {
                name: "r1",
                offset: 0,
                envelope: r1,
                clearance: 0,
                cells: false,
            }],
            shapes: vec![spacing::Shape {
                layer: m2,
                rect: r1,
                net: "",
            }],
            owners: vec![None],
            edges: vec![Some((("r1".into(), 0), ("r1".into(), 1000)))],
            groups: Vec::new(),
            device_class: Some("class_c"),
            mixed: None,
        };
        let pairs = facing::facing(&tech, LeastRows::default(), &[lf], &rf, -10_000).unwrap();
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].need(), 5);
    }

    // --- Bullet 4: class_ab (genuinely crossing bands) beside core frame:
    //     explicitly verify crossing (neither contains the other), and solve TWO
    //     side-by-side pairs through real CP-SAT lowering proving BOTH mark_a
    //     (on the part where mark_a reaches past mark_b) AND mark_b (independently)
    //     govern solved clearances so neither marker can be silently ignored! ---
    let solve_crossing_ab_beside_core = |use_tech: &Tech,
                                         tag: &str,
                                         left_cls: &str,
                                         right_has_pmos: bool|
     -> (Rows, Geometry, i64) {
        let mut devices = vec![
            mos_device(
                use_tech,
                "MP1",
                left_cls,
                Polarity::PMOS,
                ["d1", "g", "vdd", "vdd"],
                600,
                1,
            ),
            mos_device(
                use_tech,
                "MN1",
                left_cls,
                Polarity::NMOS,
                ["d1", "g", "vss", "vss"],
                600,
                1,
            ),
            mos_device(
                use_tech,
                "MN2",
                "core",
                Polarity::NMOS,
                ["d2", "g", "vss", "vss"],
                600,
                1,
            ),
        ];
        let mut right_rows = vec![
            tap_decl("vss1", "vss", "", ""),
            tx_decl("n1", &["MN2"], "up"),
        ];
        if right_has_pmos {
            devices.push(mos_device(
                use_tech,
                "MP2",
                "core",
                Polarity::PMOS,
                ["d2", "g", "vdd", "vdd"],
                600,
                1,
            ));
            right_rows = vec![
                tx_decl("p1", &["MP2"], "down"),
                tap_decl("vdd1", "vdd", "", ""),
                tap_decl("vss1", "vss", "", ""),
                tx_decl("n1", &["MN2"], "up"),
            ];
        }
        let m = Module {
            name: tag.into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "d1".into(),
                    "d2".into(),
                    "g".into(),
                    "vdd".into(),
                    "vss".into(),
                ],
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let pkg = Package {
            top: tag.into(),
            modules: vec![m],
            ..Default::default()
        };
        // Put outer transistor rows on top/bottom so mark_a (wider) and
        // mark_b (taller) genuinely cross on class_ab!
        let decls = Declarations {
            frames: vec![
                DeclaredFrame {
                    name: "f0".into(),
                    rows: vec![
                        tx_decl("p0", &["MP1"], "down"),
                        tap_decl("vdd0", "vdd", "", ""),
                        tap_decl("vss0", "vss", "", ""),
                        tx_decl("n0", &["MN1"], "up"),
                    ],
                    ..Default::default()
                },
                DeclaredFrame {
                    name: "f1".into(),
                    rows: right_rows,
                    ..Default::default()
                },
            ],
            gaps: Vec::new(),
            align: str_val("bottom"),
            ..Default::default()
        };
        let out = place_decls(
            tag,
            use_tech,
            &pkg,
            &decls,
            &Statements::default(),
            rows_placing::Carried::default(),
        )
        .unwrap_or_else(|e| panic!("{tag}: place failed: {e:?}"));
        let rows_msg = out.placed.rows.as_option().expect("rows").clone();
        let mut inputs = Inputs {
            source: Source::Diagram(PathBuf::from(format!("{tag}.stk"))),
            part: None,
            message: "Empty".into(),
            parameters: empty_parameters(),
            tech: use_tech.clone(),
            package: pkg,
            bindings: None,
            children: Children::new([]),
            subcells: Vec::new(),
            declarations: decls,
            statements: Statements::default(),
        };
        let rows_file = std::env::temp_dir().join(format!(
            "draw_mosfet_classes_{}_{}.binpb",
            std::process::id(),
            tag
        ));
        std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write");
        let mut drawing =
            draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("placed");
        let _ = std::fs::remove_file(&rows_file);
        let diag_file = std::env::temp_dir().join(format!(
            "draw_mosfet_classes_{}_{}.stk",
            std::process::id(),
            tag
        ));
        std::fs::write(&diag_file, "").expect("write diag");
        let lowered = draw_lowering::lowered(
            &mut drawing,
            &inputs,
            &Expanded {
                graph: MessageField::some(Graph::default()),
                ..Default::default()
            },
            &Said {
                block: tag,
                name: "ab_core.stk",
                path: diag_file.as_os_str(),
                script: false,
            },
            &[],
        )
        .unwrap_or_else(|e| panic!("lower {tag} failed: {:?}", e.failure));
        let _ = std::fs::remove_file(&diag_file);
        let solved_gap = lowered.choices.frame_gaps[0].nm;
        draw_lowering::applied::applied(
            &mut drawing,
            &inputs,
            &lowered.result,
            lowered.moved,
            &lowered.choices,
        )
        .unwrap_or_else(|e| panic!("apply {tag} failed: {:?}", e.failure));
        (rows_msg, drawing.cell.clone(), solved_gap)
    };

    // 4a. class_ab beside core PMOS+NMOS: mark_a (outside nwell = 2000 nm, on
    //     the part extending past mark_b) governs the solved frame gap!
    let (ab_core_a, cell_ab_a, solved_gap_ab_a) =
        solve_crossing_ab_beside_core(&tech, "ab_beside_core_a", "class_ab", true);
    let (_, _, solved_gap_b_only) =
        solve_crossing_ab_beside_core(&tech_with_b, "b_beside_core_a", "class_b", true);
    let ab_mark_a = rect_of(
        ab_core_a.frames[0]
            .shapes
            .iter()
            .find(|s| s.layer == "mark_a")
            .unwrap()
            .rect
            .as_option(),
    );
    let ab_mark_b = rect_of(
        ab_core_a.frames[0]
            .shapes
            .iter()
            .find(|s| s.layer == "mark_b")
            .unwrap()
            .rect
            .as_option(),
    );
    // Explicitly assert mark_a and mark_b CROSS (neither contains the other)!
    assert!(
        ab_mark_a.x0 < ab_mark_b.x0
            && ab_mark_b.x1 < ab_mark_a.x1
            && ab_mark_b.y0 < ab_mark_a.y0
            && ab_mark_a.y1 < ab_mark_b.y1,
        "ab_beside_core bands must genuinely cross: mark_a={ab_mark_a}, mark_b={ab_mark_b}"
    );
    let core_nwell_a = rect_of(
        ab_core_a.frames[1]
            .shapes
            .iter()
            .find(|s| s.layer == "nwell")
            .expect("core nwell")
            .rect
            .as_option(),
    );
    let nwell_clearance = core_nwell_a.x0 - ab_mark_a.x1;
    assert!(
        (2000..2005).contains(&nwell_clearance),
        "mark_a's 2000 nm outside(nwell) on the protruding part past mark_b must govern exactly (got {nwell_clearance} nm)"
    );
    let env_ab_a = rect_of(ab_core_a.frames[1].envelope.as_option()).x0
        - rect_of(ab_core_a.frames[0].envelope.as_option()).x1;
    assert_eq!(solved_gap_ab_a, env_ab_a);
    assert!(
        solved_gap_ab_a > solved_gap_b_only,
        "mark_a must strictly widen gap over class_b alone ({solved_gap_ab_a} > {solved_gap_b_only})"
    );
    let flat_ab_a: Vec<spacing::Shape<'_>> = cell_ab_a
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: s.layer.as_str(),
            rect: rect_of(s.rect.as_option()),
            net: s.net.as_str(),
        })
        .collect();
    assert_eq!(
        mos_markers::problems(&tech, &flat_ab_a).unwrap(),
        Vec::<String>::new()
    );

    // 4b. class_ab beside core NMOS-only (no nwell): mark_b (outside poly =
    //     1600 nm) independently governs the solved frame gap!
    let (ab_core_b, cell_ab_b, solved_gap_ab_b) =
        solve_crossing_ab_beside_core(&tech, "ab_beside_core_b", "class_ab", false);
    let (_, _, solved_gap_a_only) =
        solve_crossing_ab_beside_core(&tech, "a_beside_core_b", "class_a", false);
    let ab_mark_b_2 = rect_of(
        ab_core_b.frames[0]
            .shapes
            .iter()
            .find(|s| s.layer == "mark_b")
            .unwrap()
            .rect
            .as_option(),
    );
    let core_poly_b = ab_core_b.frames[1]
        .shapes
        .iter()
        .filter(|s| s.layer == "poly")
        .map(|s| rect_of(s.rect.as_option()).x0)
        .min()
        .expect("core poly");
    let poly_clearance = core_poly_b - ab_mark_b_2.x1;
    assert!(
        (1600..1605).contains(&poly_clearance),
        "mark_b's 1600 nm outside(poly) must independently govern exactly (got {poly_clearance} nm)"
    );
    let env_ab_b = rect_of(ab_core_b.frames[1].envelope.as_option()).x0
        - rect_of(ab_core_b.frames[0].envelope.as_option()).x1;
    assert_eq!(solved_gap_ab_b, env_ab_b);
    assert!(
        solved_gap_ab_b > solved_gap_a_only,
        "mark_b must strictly widen gap over class_a alone ({solved_gap_ab_b} > {solved_gap_a_only})"
    );
    let flat_ab_b: Vec<spacing::Shape<'_>> = cell_ab_b
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: s.layer.as_str(),
            rect: rect_of(s.rect.as_option()),
            net: s.net.as_str(),
        })
        .collect();
    assert_eq!(
        mos_markers::problems(&tech, &flat_ab_b).unwrap(),
        Vec::<String>::new()
    );

    // --- Bullet 5: finish refuses a gate under mark_b alone (no class), and
    //     takes view under mark_a alone (poly-diff drawn = 290, NOT mark_b's 355!)
    //     for a shape under mark_a alone! ---
    let b_only_shapes = vec![
        spacing::Shape {
            layer: "mark_b",
            rect: Rect::new(0, 0, 2000, 2000),
            net: "",
        },
        spacing::Shape {
            layer: "diff",
            rect: Rect::new(300, 600, 1700, 1400),
            net: "d",
        },
        spacing::Shape {
            layer: "poly",
            rect: Rect::new(800, 500, 1100, 1500),
            net: "g",
        },
    ];
    let b_only_problems = mos_markers::problems(&tech, &b_only_shapes).unwrap();
    assert!(
        b_only_problems
            .iter()
            .any(|p| p.contains("mark_b") && p.contains("no MOSFET class")),
        "gate under mark_b alone must be refused: {b_only_problems:?}"
    );
    // View under mark_a alone: poly-diff drawn_space = ceil_5(260 * 1.10) = 290 nm
    // (whereas mark_b would ask ceil_5(320 * 1.10) = 355 nm). Put a shoulder at
    // 300 nm from gate: passes under mark_a alone, blocked under mark_a + mark_b!
    let a_view_space = tech
        .under(["mark_a"])
        .unwrap()
        .drawn_space("poly", Some("diff"), LeastRows::default())
        .unwrap();
    let ab_view_space = tech
        .under(["mark_a", "mark_b"])
        .unwrap()
        .drawn_space("poly", Some("diff"), LeastRows::default())
        .unwrap();
    assert!(
        a_view_space < 300 && 300 < ab_view_space,
        "{a_view_space} < 300 < {ab_view_space}"
    );
    let test_shoulder_under = |markers: &[&str]| -> bool {
        let mut shapes = vec![
            Kept {
                layer: "diff".into(),
                rect: Rect::new(0, 0, 1600, 400),
                net: "s".into(),
                relaxed_strip: false,
            },
            Kept {
                layer: "diff".into(),
                rect: Rect::new(0, 0, 700, 900),
                net: "s".into(),
                relaxed_strip: false,
            },
            Kept {
                layer: "poly".into(),
                rect: Rect::new(1000, -220, 1280, 620),
                net: "g".into(),
                relaxed_strip: false,
            },
        ];
        for &m in markers {
            shapes.push(Kept {
                layer: m.into(),
                rect: Rect::new(-1000, -1000, 3000, 2000),
                net: String::new(),
                relaxed_strip: false,
            });
        }
        let gate = shapes[2].clone();
        let room = Room {
            bbox: Rect::new(-2000, -2000, 4000, 3000),
            least: LeastRows::default(),
            pins: Vec::new(),
            abutting: Vec::new(),
            allowed: Vec::new(),
            checked_abutment: None,
            separations: Vec::new(),
            keep_off: Vec::new(),
            capacitor_bases: Default::default(),
            allow_min_space: Vec::new(),
            deck_plates: Default::default(),
            plate_metal: Default::default(),
            wide_metal: Default::default(),
            checked_sites: Vec::new(),
        };
        let caps = relaxed_caps::end_caps(
            &tech,
            &tech,
            &room,
            &[gate],
            &shapes,
            &HashMap::new(),
            &[],
            &[],
        )
        .expect("end_caps");
        caps.iter()
            .find(|c| c.end == "high")
            .unwrap()
            .strip
            .is_some()
    };
    assert!(
        test_shoulder_under(&["mark_a"]),
        "at 300 nm from shoulder, gate under mark_a alone must lengthen (view space {a_view_space})"
    );
    assert!(
        !test_shoulder_under(&["mark_a", "mark_b"]),
        "at 300 nm from shoulder, gate under mark_a+mark_b must stay unlengthened (view space {ab_view_space})"
    );

    // --- Bullet 6: seam table with mark_a returns mark_a's figures and none of
    //     mark_b's; with both mark_a and mark_b returns the larger of the two. ---
    let only_a: BTreeSet<&str> = ["mark_a", "nwell", "poly", "diff"].into_iter().collect();
    let both_ab: BTreeSet<&str> = ["mark_a", "mark_b", "nwell", "poly", "diff"]
        .into_iter()
        .collect();
    assert_eq!(
        rows::seams::space(&tech, LeastRows::default(), "nwell", "nwell", &only_a).unwrap(),
        1600
    );
    assert_eq!(
        rows::seams::space(&tech, LeastRows::default(), "poly", "diff", &only_a).unwrap(),
        260
    );
    assert_eq!(
        rows::seams::space(&tech, LeastRows::default(), "nwell", "nwell", &both_ab).unwrap(),
        1800
    );
    assert_eq!(
        rows::seams::space(&tech, LeastRows::default(), "poly", "diff", &both_ab).unwrap(),
        320
    );

    // --- Bullets 7 & 8: abutting cells (class_a vs class_c, and class_a vs core)
    //     open gap when margins leave marker space unmet, and abut edge-to-edge
    //     when margins leave marker space met! ---
    let place_abutting_pair =
        |tag: &str, left_shapes: Vec<Shape>, right_shapes: Vec<Shape>| -> i64 {
            let make_lib = |name: &str, shapes: Vec<Shape>| Library {
                top: name.into(),
                pdk: "gf180mcuD".into(),
                cells: vec![Cell {
                    name: name.into(),
                    body: Some(cell::Body::Geometry(Box::new(Geometry {
                        shapes,
                        abutting: vec![
                            EnumValue::from(port::Edge::LEFT),
                            EnumValue::from(port::Edge::RIGHT),
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let lib_l = make_lib("cell_l", left_shapes);
            let lib_r = make_lib("cell_r", right_shapes);
            let mod_l = Module {
                name: "cell_l".into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: vec![port_msg("vss", port::Direction::INOUT, port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["vss".into()],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let mod_r = Module {
                name: "cell_r".into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: vec![port_msg("vss", port::Direction::INOUT, port::Role::GROUND)],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["vss".into()],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let top_mod = Module {
                name: tag.into(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["vss".into()],
                    instances: vec![
                        Instance {
                            name: "XL".into(),
                            module: "cell_l".into(),
                            connections: vec![Connection {
                                port: "vss".into(),
                                net: "vss".into(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        Instance {
                            name: "XR".into(),
                            module: "cell_r".into(),
                            connections: vec![Connection {
                                port: "vss".into(),
                                net: "vss".into(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let pkg = Package {
                top: tag.into(),
                modules: vec![top_mod, mod_l, mod_r],
                ..Default::default()
            };
            let decls = Declarations {
                frames: vec![DeclaredFrame {
                    rows: vec![DeclaredRow {
                        row: Some(declared_row::Row::Instances(Box::new(Instances {
                            name: str_val("row"),
                            left: vec!["XL".into(), "XR".into()],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let out = place_decls(
                tag,
                &tech,
                &pkg,
                &decls,
                &Statements::default(),
                rows_placing::Carried {
                    cells: vec![lib_l, lib_r],
                    modules: true,
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("{tag}: place abutting failed: {e:?}"));
            let placed_row = &out.placed.placed_rows[0];
            assert_eq!(placed_row.placements.len(), 2);
            let xl_x = placed_row.placements[0].x;
            let xr_x = placed_row.placements[1].x;
            // Each cell has bbox x in [0, 4000], so gap between boxes = (xr_x - xl_x) - 4000.
            (xr_x - xl_x) - 4000
        };
    let box_rail = |layer: &str, r: Rect| Shape {
        layer: layer.into(),
        rect: rect_msg(r),
        net: String::new(),
        ..Default::default()
    };
    let m1_box_l = || Shape {
        layer: "m1".into(),
        rect: rect_msg(Rect::new(0, 0, 4000, 400)),
        net: "vss".into(),
        ..Default::default()
    };
    let m1_box_r = || Shape {
        layer: "m1".into(),
        rect: rect_msg(Rect::new(0, 2200, 4000, 2600)),
        net: "vss".into(),
        ..Default::default()
    };

    // Bullet 7: class_a cell (mark_a) abutting class_c cell (mark_c);
    // marker_space(mark_a, mark_c) = 800 nm.
    // Short margins: mark_a ends 150 nm from right edge, mark_c starts 150 nm
    // from left edge -> edge-to-edge distance = 300 < 800 -> opens gap by 500 nm!
    let gap_ac_short = place_abutting_pair(
        "abut_ac_short",
        vec![
            m1_box_l(),
            box_rail("mark_a", Rect::new(500, 600, 3850, 2000)),
        ],
        vec![
            m1_box_r(),
            box_rail("mark_c", Rect::new(150, 600, 3500, 2000)),
        ],
    );
    assert_eq!(
        gap_ac_short, 500,
        "abutting mark_a + mark_c with 300 nm combined margin must open gap by 500 nm to meet 800 nm"
    );
    // Control: margins 400 + 400 = 800 nm -> edge-to-edge (gap 0)!
    let gap_ac_wide = place_abutting_pair(
        "abut_ac_wide",
        vec![
            m1_box_l(),
            box_rail("mark_a", Rect::new(500, 600, 3600, 2000)),
        ],
        vec![
            m1_box_r(),
            box_rail("mark_c", Rect::new(400, 600, 3500, 2000)),
        ],
    );
    assert_eq!(
        gap_ac_wide, 0,
        "control with 800 nm combined margin abuts edge-to-edge"
    );

    // Bullet 8: class_a cell (mark_a) abutting core cell (poly);
    // marker_space(mark_a, poly) = 250 nm.
    // Short margins: mark_a ends 100 nm from right edge, poly starts 100 nm
    // from left edge -> edge-to-edge distance = 200 < 250 -> opens gap by 50 nm!
    let gap_ap_short = place_abutting_pair(
        "abut_ap_short",
        vec![
            m1_box_l(),
            box_rail("mark_a", Rect::new(500, 600, 3900, 2000)),
        ],
        vec![m1_box_r(), box_rail("poly", Rect::new(100, 600, 500, 2000))],
    );
    assert_eq!(
        gap_ap_short, 50,
        "abutting mark_a + core poly with 200 nm combined margin must open gap by 50 nm to meet 250 nm"
    );
    // Control: margins 150 + 150 = 300 >= 250 nm -> edge-to-edge (gap 0)!
    let gap_ap_wide = place_abutting_pair(
        "abut_ap_wide",
        vec![
            m1_box_l(),
            box_rail("mark_a", Rect::new(500, 600, 3850, 2000)),
        ],
        vec![m1_box_r(), box_rail("poly", Rect::new(150, 600, 550, 2000))],
    );
    assert_eq!(
        gap_ap_wide, 0,
        "control with 300 nm combined margin abuts edge-to-edge"
    );

    // Same-marker abutment (class_a abutting class_a; mark_a min_space_nm = 400):
    // 1. Aligned bands touching right at the abutting edge must NOT be joined
    //    at zero separation; gap must open to mark_a's 400 nm min_space_nm!
    let gap_aa_touching = place_abutting_pair(
        "abut_aa_touching",
        vec![
            m1_box_l(),
            box_rail("mark_a", Rect::new(500, 600, 4000, 2000)),
        ],
        vec![
            m1_box_r(),
            box_rail("mark_a", Rect::new(0, 600, 3500, 2000)),
        ],
    );
    assert_eq!(
        gap_aa_touching, 400,
        "aligned touching mark_a bands must NOT join across an abutting seam; must open to 400 nm"
    );
    // 2. Inset margins too small (150 + 150 = 300 < 400) must open by 100 nm.
    let gap_aa_short = place_abutting_pair(
        "abut_aa_short",
        vec![
            m1_box_l(),
            box_rail("mark_a", Rect::new(500, 600, 3850, 2000)),
        ],
        vec![
            m1_box_r(),
            box_rail("mark_a", Rect::new(150, 600, 3500, 2000)),
        ],
    );
    assert_eq!(
        gap_aa_short, 100,
        "mark_a + mark_a with 300 nm combined margin must open gap by 100 nm to meet 400 nm"
    );
    // 3. Sufficient margins (200 + 200 = 400 >= 400) place edge-to-edge (gap 0).
    let gap_aa_wide = place_abutting_pair(
        "abut_aa_wide",
        vec![
            m1_box_l(),
            box_rail("mark_a", Rect::new(500, 600, 3800, 2000)),
        ],
        vec![
            m1_box_r(),
            box_rail("mark_a", Rect::new(200, 600, 3500, 2000)),
        ],
    );
    assert_eq!(
        gap_aa_wide, 0,
        "mark_a + mark_a with 400 nm combined margin must abut edge-to-edge"
    );
}

/// A module of `devices`, on the nets that they name, placed natively as one
/// frame of `rows`, with `statements`.
fn place_frame(
    tag: &str,
    tech: &Tech,
    devices: Vec<Device>,
    rows: Vec<DeclaredRow>,
    statements: &Statements,
) -> Result<rows_placing::Placement, rows_placing::Failed> {
    place_frame_gaps(tag, tech, devices, rows, Vec::new(), statements)
}

/// [`place_frame`] with the gaps between its rows, top to bottom, stated.
fn place_frame_gaps(
    tag: &str,
    tech: &Tech,
    devices: Vec<Device>,
    rows: Vec<DeclaredRow>,
    gaps: Vec<StatedGap>,
    statements: &Statements,
) -> Result<rows_placing::Placement, rows_placing::Failed> {
    let (package, declarations) = frame_inputs(tag, devices, rows, gaps);
    place_decls(
        tag,
        tech,
        &package,
        &declarations,
        statements,
        rows_placing::Carried::default(),
    )
}

/// A module of `devices`, on the nets that they name, and one frame of
/// `rows` with `gaps` stated.
fn frame_inputs(
    tag: &str,
    devices: Vec<Device>,
    rows: Vec<DeclaredRow>,
    gaps: Vec<StatedGap>,
) -> (Package, Declarations) {
    let mut nets = BTreeSet::new();
    for d in &devices {
        if let Some(device::Kind::Mosfet(m)) = &d.kind {
            for n in [&m.d, &m.g, &m.s, &m.b] {
                nets.insert(n.clone());
            }
        }
    }
    let package = Package {
        top: tag.into(),
        modules: vec![Module {
            name: tag.into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: nets.into_iter().collect(),
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
            gaps,
            ..Default::default()
        }],
        ..Default::default()
    };
    (package, declarations)
}

/// A gap stated at least `nm`, or pinned at it.
fn stated(nm: i64, at_least: bool) -> StatedGap {
    StatedGap {
        gap: Some(if at_least {
            stated_gap::Gap::AtLeast(nm)
        } else {
            stated_gap::Gap::Nm(nm)
        }),
        ..Default::default()
    }
}

/// An NMOS of `class`, one finger 600 nm wide, on drain `d`, gate `g` and
/// vss.
fn nmos_of(tech: &Tech, name: &str, class: &str, d: &str, g: &str) -> Device {
    mos_device(
        tech,
        name,
        class,
        Polarity::NMOS,
        [d, g, "vss", "vss"],
        600,
        1,
    )
}

/// Each row's name and markers, as the placement records them.
fn row_markers(rows: &Rows) -> Vec<(String, Vec<String>)> {
    rows.rows
        .iter()
        .map(|r| (r.name.clone(), r.markers.clone()))
        .collect()
}

/// The rectangles of the rows' shapes on `layer`.
fn layer_rects(rows: &Rows, layer: &str) -> Vec<Rect> {
    rows.shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| rect_of(s.rect.as_option()))
        .collect()
}

/// The Euclidean distance between two rectangles, rounded down, 0 where
/// they touch or overlap.
fn rect_distance(a: Rect, b: Rect) -> i64 {
    let dx = (b.x0 - a.x1).max(a.x0 - b.x1).max(0);
    let dy = (b.y0 - a.y1).max(a.y0 - b.y1).max(0);
    ((dx * dx + dy * dy) as f64).sqrt() as i64
}

fn contains(outer: Rect, inner: Rect) -> bool {
    outer.x0 <= inner.x0 && outer.y0 <= inner.y0 && inner.x1 <= outer.x1 && inner.y1 <= outer.y1
}

/// Every band of `marker` keeps the marker's outside spaces from each shape
/// on diffusion and poly that no band of it covers, and every two bands of
/// it the marker's own space.
fn assert_bands_keep_their_spaces(tech: &Tech, rows: &Rows, marker: &str, case: &str) {
    let bands = layer_rects(rows, marker);
    for layer in ["diff", "poly"] {
        let space = tech.marker_space(marker, layer).expect("marker space");
        for r in layer_rects(rows, layer) {
            if bands.iter().any(|b| contains(*b, r)) {
                continue;
            }
            for b in &bands {
                assert!(
                    rect_distance(*b, r) >= space,
                    "{case}: {layer} {r:?} stands {} nm from {marker} {b:?}, below {space}",
                    rect_distance(*b, r)
                );
            }
        }
    }
    let own = tech.marker_space(marker, marker).expect("marker space");
    for (i, a) in bands.iter().enumerate() {
        for b in &bands[i + 1..] {
            assert!(
                rect_distance(*a, *b) >= own,
                "{case}: {marker} bands {a:?} and {b:?}"
            );
        }
    }
}

#[test]
fn step6_rows_take_their_markers_and_each_marker_a_band_over_each_run() {
    let tech = gf180_fixture_tech(FixtureOptions::default());
    let n = |name: &str, class: &str, d: &str| {
        mos_device(
            &tech,
            name,
            class,
            Polarity::NMOS,
            [d, "g", "vss", "vss"],
            600,
            1,
        )
    };
    let marks = |list: &[&str]| list.iter().map(|m| (*m).to_string()).collect::<Vec<_>>();

    // Core NMOS, the substrate's taps, thick NMOS: the taps between the
    // classes under no marker, the band over the thick row alone.
    let placed = place_frame(
        "core_taps_thick",
        &tech,
        vec![n("M1", "core", "d1"), n("M2", "thick_oxide", "d2")],
        vec![
            tx_decl("n_core", &["M1"], "down"),
            tap_decl("vss", "vss", "", ""),
            tx_decl("n_thick", &["M2"], "up"),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("core, taps, thick places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    assert_eq!(
        row_markers(rows),
        vec![
            ("n_core".to_string(), marks(&[])),
            ("vss".to_string(), marks(&[])),
            ("n_thick".to_string(), marks(&["dualgate"])),
        ]
    );
    assert_eq!(layer_rects(rows, "dualgate").len(), 1);
    assert_bands_keep_their_spaces(&tech, rows, "dualgate", "core_taps_thick");

    // {A} above {A, B}, the taps below: A's band over all three rows, B's
    // over the second and the taps, which take the markers of their one
    // neighbour.
    let placed = place_frame(
        "a_ab",
        &tech,
        vec![n("M1", "class_a", "d1"), n("M2", "class_ab", "d2")],
        vec![
            tx_decl("n_a", &["M1"], "down"),
            tx_decl("n_ab", &["M2"], "down"),
            tap_decl("vss", "vss", "", ""),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("A, AB places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    assert_eq!(
        row_markers(rows),
        vec![
            ("n_a".to_string(), marks(&["mark_a"])),
            ("n_ab".to_string(), marks(&["mark_a", "mark_b"])),
            ("vss".to_string(), marks(&["mark_a", "mark_b"])),
        ]
    );
    let a = layer_rects(rows, "mark_a");
    let b = layer_rects(rows, "mark_b");
    assert_eq!((a.len(), b.len()), (1, 1));
    assert!(contains(a[0], b[0]) || a[0].y1 > b[0].y1, "{a:?} {b:?}");

    // {A}, the substrate's taps, {C}: the taps under neither, two bands at
    // `Tech::marker_space(A, C)` apart or more.
    let placed = place_frame(
        "a_taps_c",
        &tech,
        vec![n("M1", "class_a", "d1"), n("M2", "class_c", "d2")],
        vec![
            tx_decl("n_a", &["M1"], "down"),
            tap_decl("vss", "vss", "", ""),
            tx_decl("n_c", &["M2"], "up"),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("A, taps, C places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    assert_eq!(
        row_markers(rows),
        vec![
            ("n_a".to_string(), marks(&["mark_a"])),
            ("vss".to_string(), marks(&[])),
            ("n_c".to_string(), marks(&["mark_c"])),
        ]
    );
    let (a, c) = (layer_rects(rows, "mark_a"), layer_rects(rows, "mark_c"));
    assert_eq!((a.len(), c.len()), (1, 1));
    assert!(
        rect_distance(a[0], c[0]) >= tech.marker_space("mark_a", "mark_c").expect("marker space")
    );
    assert_bands_keep_their_spaces(&tech, rows, "mark_a", "a_taps_c");
    assert_bands_keep_their_spaces(&tech, rows, "mark_c", "a_taps_c");

    // Thick, core, thick between the substrate's taps: two bands, one over
    // each thick row and its taps, the core row outside both.
    let placed = place_frame(
        "thick_core_thick",
        &tech,
        vec![
            n("M1", "thick_oxide", "d1"),
            n("M2", "core", "d2"),
            n("M3", "thick_oxide", "d3"),
        ],
        vec![
            tap_decl("top", "vss", "", ""),
            tx_decl("n1", &["M1"], "up"),
            tx_decl("n2", &["M2"], "down"),
            tx_decl("n3", &["M3"], "down"),
            tap_decl("bottom", "vss", "", ""),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("thick, core, thick places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    assert_eq!(
        row_markers(rows)
            .into_iter()
            .map(|(_, m)| m)
            .collect::<Vec<_>>(),
        vec![
            marks(&["dualgate"]),
            marks(&["dualgate"]),
            marks(&[]),
            marks(&["dualgate"]),
            marks(&["dualgate"]),
        ]
    );
    assert_eq!(layer_rects(rows, "dualgate").len(), 2);
    assert_bands_keep_their_spaces(&tech, rows, "dualgate", "thick_core_thick");
}

#[test]
fn step6_a_bands_bound_beyond_a_neighbour_is_given_whole_in_beyond() {
    // mark_c's own space, 3 um, past what the core row between two runs of
    // class_c leaves between their bands.
    let tech = gf180_fixture_tech(FixtureOptions {
        mark_c_space_nm: 3000,
        ..FixtureOptions::default()
    });
    let n = |name: &str, class: &str, d: &str| {
        mos_device(
            &tech,
            name,
            class,
            Polarity::NMOS,
            [d, "g", "vss", "vss"],
            600,
            1,
        )
    };
    let placed = place_frame(
        "c_core_c",
        &tech,
        vec![
            n("M1", "class_c", "d1"),
            n("M2", "core", "d2"),
            n("M3", "class_c", "d3"),
        ],
        vec![
            tap_decl("top", "vss", "", ""),
            tx_decl("n1", &["M1"], "up"),
            tx_decl("n2", &["M2"], "down"),
            tx_decl("n3", &["M3"], "down"),
            tap_decl("bottom", "vss", "", ""),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("C, core, C places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let bands = layer_rects(rows, "mark_c");
    assert_eq!(bands.len(), 2, "{bands:?}");
    // The bound binds: the stacking raised the upper run to it, exactly.
    assert_eq!(rect_distance(bands[0], bands[1]), 3000, "{bands:?}");
    // It is given whole between the two class_c rows, which aren't
    // neighbours, and is no step 3 bound of `marker_bounds`.
    let found: Vec<_> = rows
        .beyond
        .iter()
        .filter(|a| a.reason.contains("mark_c"))
        .map(|a| (a.lower.as_str(), a.upper.as_str()))
        .collect();
    assert!(
        found.iter().any(|(l, u)| (*l, *u) == ("n3", "n1")),
        "beyond: {:?}",
        rows.beyond
    );
    for apart in &rows.marker_bounds {
        assert!(
            !(apart.lower == "n3" && apart.upper == "n1"),
            "a band's bound between runs among marker_bounds: {apart:?}"
        );
    }
    // The leasts hold the neighbours' own rules alone: the two gaps between
    // n1, n2 and n3, the second and third of the frame's four, sum to less
    // than the bound.
    assert_eq!(rows.least.len(), 4, "{:?}", rows.least);
    let sum = rows.least[1] + rows.least[2];
    let bound = rows
        .beyond
        .iter()
        .find(|a| a.reason.contains("mark_c"))
        .map(|a| a.least)
        .expect("the bound");
    assert!(
        sum < bound,
        "the leasts {sum} already hold the bound {bound}"
    );
}

#[test]
fn step6_a_connected_wells_rows_share_their_own_wells_markers() {
    let tech = gf180_fixture_tech(FixtureOptions::default());
    let p = |name: &str, class: &str, d: &str| {
        mos_device(
            &tech,
            name,
            class,
            Polarity::PMOS,
            [d, "g", "vdd", "vdd"],
            1200,
            1,
        )
    };
    let n = |name: &str, class: &str, d: &str| {
        mos_device(
            &tech,
            name,
            class,
            Polarity::NMOS,
            [d, "g", "vss", "vss"],
            600,
            1,
        )
    };
    let marks = |list: &[&str]| list.iter().map(|m| (*m).to_string()).collect::<Vec<_>>();

    // Thick PMOS, its well's taps, core PMOS: one well of two own-wells
    // sets, refused at the core row.
    let err = place_frame(
        "thick_vdd_core",
        &tech,
        vec![p("M1", "thick_oxide", "d1"), p("M2", "core", "d2")],
        vec![
            tx_decl("p1", &["M1"], "down"),
            tap_decl("vdd", "vdd", "", ""),
            tx_decl("p2", &["M2"], "up"),
            tap_decl("vdd2", "vdd", "", ""),
        ],
        &Statements::default(),
    )
    .expect_err("one well of two own-wells sets is refused");
    let words = err.refusal().expect("refusal words");
    assert!(
        words.contains("would share an n-well")
            && words.contains("dualgate")
            && words.contains("put a row outside wells between them"),
        "{words}"
    );

    // Thick PMOS next to core PMOS: refused alike.
    let err = place_frame(
        "thick_core_pmos",
        &tech,
        vec![p("M1", "thick_oxide", "d1"), p("M2", "core", "d2")],
        vec![
            tx_decl("p1", &["M1"], "down"),
            tx_decl("p2", &["M2"], "down"),
            tap_decl("vdd", "vdd", "", ""),
        ],
        &Statements::default(),
    )
    .expect_err("thick PMOS next to core PMOS is refused");
    assert!(
        err.refusal()
            .expect("refusal words")
            .contains("would share an n-well")
    );

    // Thick PMOS, its taps, the substrate's taps, core PMOS, its taps: two
    // wells, each with its taps, the upper taps under the band with the
    // PMOS in their well, the wells at the larger of their spaces.
    let placed = place_frame(
        "two_wells",
        &tech,
        vec![
            p("M1", "thick_oxide", "d1"),
            p("M2", "core", "d2"),
            n("M3", "core", "d3"),
        ],
        vec![
            tx_decl("p1", &["M1"], "down"),
            tap_decl("vdd1", "vdd", "", ""),
            tap_decl("vss", "vss", "", ""),
            tx_decl("p2", &["M2"], "up"),
            tap_decl("vdd2", "vdd", "", ""),
            tx_decl("n3", &["M3"], "down"),
            tap_decl("vss2", "vss", "", ""),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("two wells place: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    assert_eq!(
        row_markers(rows)
            .into_iter()
            .map(|(_, m)| m)
            .collect::<Vec<_>>(),
        vec![
            marks(&["dualgate"]),
            marks(&["dualgate"]),
            marks(&[]),
            marks(&[]),
            marks(&[]),
            marks(&[]),
            marks(&[]),
        ]
    );
    let mut wells = layer_rects(rows, "nwell");
    wells.sort_by_key(|w| w.y0);
    assert_eq!(wells.len(), 2, "{wells:?}");
    let thick = tech.under(["dualgate"]).expect("dualgate view");
    let space = thick
        .space("nwell", None)
        .expect("nwell space")
        .max(tech.space("nwell", None).expect("nwell space"));
    assert!(
        wells[1].y0 - wells[0].y1 >= space,
        "{wells:?} below {space}"
    );
    assert_bands_keep_their_spaces(&tech, rows, "dualgate", "two_wells");

    // {A} PMOS beside {A, B} PMOS, B without own wells: one well.
    let placed = place_frame(
        "a_ab_pmos",
        &tech,
        vec![p("M1", "class_a", "d1"), p("M2", "class_ab", "d2")],
        vec![
            tx_decl("p1", &["M1"], "down"),
            tx_decl("p2", &["M2"], "down"),
            tap_decl("vdd", "vdd", "", ""),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("A beside AB PMOS places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    assert_eq!(
        row_markers(rows),
        vec![
            ("p1".to_string(), marks(&["mark_a"])),
            ("p2".to_string(), marks(&["mark_a", "mark_b"])),
            ("vdd".to_string(), marks(&["mark_a", "mark_b"])),
        ]
    );
    let wells = layer_rects(rows, "nwell");
    let joined = wells.iter().fold(None::<Rect>, |acc, w| {
        Some(match acc {
            None => *w,
            Some(a) => Rect::new(
                a.x0.min(w.x0),
                a.y0.min(w.y0),
                a.x1.max(w.x1),
                a.y1.max(w.y1),
            ),
        })
    });
    let joined = joined.expect("a well");
    for w in &wells {
        assert!(
            wells.iter().all(|o| rect_distance(*w, *o) == 0),
            "one connected well: {wells:?} ({joined:?})"
        );
    }
}

#[test]
fn step6_rings_of_two_classes_and_rings_of_taps_alone_are_refused() {
    let tech = gf180_fixture_tech(FixtureOptions::default());
    let n = |name: &str, class: &str, d: &str| {
        mos_device(
            &tech,
            name,
            class,
            Polarity::NMOS,
            [d, "g", "vss", "vss"],
            600,
            1,
        )
    };
    let err = place_frame(
        "ring_two_classes",
        &tech,
        vec![n("M1", "thick_oxide", "d1"), n("M2", "core", "d2")],
        vec![
            tap_decl("g_top", "vss", "g", ""),
            tx_decl("n1", &["M1"], "down"),
            tx_decl("n2", &["M2"], "down"),
            tap_decl("g_bottom", "vss", "g", ""),
        ],
        &Statements::default(),
    )
    .expect_err("a ring around rows of two classes is refused");
    let words = err.refusal().expect("refusal words");
    assert!(
        words.contains("surrounds M1, a thick_oxide device, and M2, a core device")
            && words.contains("give each class a ring of its own"),
        "{words}"
    );

    let err = place_frame(
        "ring_of_taps",
        &tech,
        vec![n("M1", "core", "d1")],
        vec![
            tx_decl("n1", &["M1"], "down"),
            tap_decl("vss", "vss", "", ""),
            tap_decl("g_top", "vss", "g", ""),
            tap_decl("inner", "vss", "", ""),
            tap_decl("g_bottom", "vss", "g", ""),
        ],
        &Statements::default(),
    )
    .expect_err("a ring around tap rows alone is refused");
    let words = err.refusal().expect("refusal words");
    assert!(
        words.contains("surrounds no row of transistors")
            && words.contains("a ring surrounds rows of transistors and their taps"),
        "{words}"
    );
}

#[test]
fn step6_a_mixed_frame_moved_by_the_solve_is_placed_again_at_its_gaps() {
    // Thick, core, thick above the substrate's taps, each source off its
    // body and each finger 1 um wide, so that its contacts' m1 is of m1's
    // least area with no wire, its gaps widened unevenly by the routing: the CP-SAT lowering
    // moves its rows, and native placement on the solved gaps (`Again`)
    // stands each row where the solve put it and draws each band at its
    // edges' rows there, the two bands apart and every contributor inside
    // its band, `finish` passing.
    let tech = gf180_fixture_tech(FixtureOptions::default());
    let n = |name: &str, class: &str, k: u8| {
        mos_device(
            &tech,
            name,
            class,
            Polarity::NMOS,
            [&format!("d{k}"), &format!("g{k}"), &format!("s{k}"), "vss"],
            1000,
            1,
        )
    };
    let devices = vec![
        n("M1", "thick_oxide", 1),
        n("M2", "core", 2),
        n("M3", "thick_oxide", 3),
    ];
    let rows = vec![
        tx_decl("n1", &["M1"], "down"),
        tx_decl("n2", &["M2"], "down"),
        tx_decl("n3", &["M3"], "down"),
        tap_decl("bottom", "vss", "", ""),
    ];
    let (package, declarations) = frame_inputs("mixed_again", devices, rows, Vec::new());
    let pin = |rows: &Rows, prefix: &str| {
        rows.pins
            .iter()
            .find(|p| p.name.starts_with(prefix))
            .unwrap_or_else(|| panic!("no pin {prefix}"))
            .clone()
    };
    let drawn = draw_and_finish_frame(
        "mixed_again",
        tech.clone(),
        package,
        declarations,
        &|rows: &Rows| {
            let (p0, p1, p2) = (
                pin(rows, "n1.g1.gate."),
                pin(rows, "n2.g2.gate."),
                pin(rows, "bottom."),
            );
            spread_graph([&p0, &p1, &p2], false)
        },
    );
    let pre = &drawn.pre_rows;
    let again = drawn
        .moved_rows
        .as_ref()
        .expect("the solve moves the rows and places them again");
    let pre_gaps: Vec<i64> = pre
        .rows
        .windows(2)
        .map(|w| rect_of(w[0].envelope.as_option()).y0 - rect_of(w[1].envelope.as_option()).y1)
        .collect();
    let deltas: BTreeSet<i64> = drawn
        .solver_gaps
        .iter()
        .zip(&pre_gaps)
        .map(|((_, _, solved), initial)| solved - initial)
        .collect();
    assert!(
        deltas.iter().any(|d| *d > 0) && deltas.len() >= 2,
        "the solve widens the gaps unevenly: {pre_gaps:?} -> {:?}",
        drawn.solver_gaps
    );
    // Each row's offset where the solved gaps put it, from the bottom row's.
    let local: HashMap<&str, (i64, i64)> = pre
        .rows
        .iter()
        .map(|r| {
            let e = rect_of(r.envelope.as_option());
            (r.name.as_str(), (e.y0 - r.offset, e.y1 - r.offset))
        })
        .collect();
    let bottom = pre.rows.last().expect("rows");
    let mut solved: HashMap<&str, i64> = HashMap::new();
    solved.insert(bottom.name.as_str(), bottom.offset);
    for (upper, lower, gap) in drawn.solver_gaps.iter().rev() {
        let at = solved[lower.as_str()] + local[lower.as_str()].1 + gap - local[upper.as_str()].0;
        solved.insert(upper.as_str(), at);
    }
    for r in &again.rows {
        assert_eq!(
            r.offset,
            solved[r.name.as_str()],
            "row {} placed again",
            r.name
        );
    }
    // Each band at its pre-solve edges' rows, where the solve stood them.
    let pre_bands: Vec<(usize, Rect)> = pre
        .shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.layer == "dualgate")
        .map(|(i, s)| (i, rect_of(s.rect.as_option())))
        .collect();
    assert_eq!(pre_bands.len(), 2);
    let mut projected: Vec<Rect> = pre_bands
        .iter()
        .map(|(i, band)| {
            let edges = pre
                .edges
                .iter()
                .find(|e| e.shape as usize == *i)
                .expect("a band's edges");
            let (b, t) = (
                edges.bottom.as_option().expect("bottom"),
                edges.top.as_option().expect("top"),
            );
            Rect::new(
                band.x0,
                solved[b.row.as_str()] + b.above,
                band.x1,
                solved[t.row.as_str()] + t.above,
            )
        })
        .collect();
    let mut again_bands = layer_rects(again, "dualgate");
    projected.sort_by_key(|r| r.y0);
    again_bands.sort_by_key(|r| r.y0);
    assert_eq!(again_bands, projected);
    assert_bands_keep_their_spaces(&tech, again, "dualgate", "mixed_again solved");
    let flat: Vec<spacing::Shape<'_>> = drawn
        .cell
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: s.layer.as_str(),
            rect: rect_of(s.rect.as_option()),
            net: s.net.as_str(),
        })
        .collect();
    assert_eq!(
        mos_markers::problems(&tech, &flat).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn step6_a_mixed_frames_leasts_and_bounds_hold_whatever_its_gaps_stated() {
    // C, core, C, mark_c's own space binding beyond a neighbour: the leasts
    // and the bounds given whole are the same with no gap stated, with the
    // gap below the core row stated at least wide enough to hold the bound,
    // and with both gaps pinned at values that hold it, the upper below what
    // a least folded into it would be.
    let tech = gf180_fixture_tech(FixtureOptions {
        mark_c_space_nm: 3000,
        ..FixtureOptions::default()
    });
    let devices = || {
        vec![
            nmos_of(&tech, "M1", "class_c", "d1", "g"),
            nmos_of(&tech, "M2", "core", "d2", "g"),
            nmos_of(&tech, "M3", "class_c", "d3", "g"),
        ]
    };
    let rows = || {
        vec![
            tap_decl("top", "vss", "", ""),
            tx_decl("n1", &["M1"], "up"),
            tx_decl("n2", &["M2"], "down"),
            tx_decl("n3", &["M3"], "down"),
            tap_decl("bottom", "vss", "", ""),
        ]
    };
    let place = |gaps: Vec<StatedGap>| {
        let placed = place_frame_gaps(
            "c_core_c",
            &tech,
            devices(),
            rows(),
            gaps,
            &Statements::default(),
        )
        .unwrap_or_else(|e| panic!("C, core, C places: {e:?}"));
        placed.placed.rows.as_option().expect("rows").clone()
    };
    let free = place(Vec::new());
    let bound = free
        .beyond
        .iter()
        .find(|a| a.reason.contains("mark_c"))
        .expect("the bands' bound")
        .least;
    let offset = |rows: &Rows, name: &str| {
        rows.rows
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.offset)
            .expect("row")
    };
    let gaps_of = |rows: &Rows| {
        let env = |name: &str| {
            rect_of(
                rows.rows
                    .iter()
                    .find(|r| r.name == name)
                    .expect("row")
                    .envelope
                    .as_option(),
            )
        };
        (env("n1").y0 - env("n2").y1, env("n2").y0 - env("n3").y1)
    };
    let (upper, lower) = gaps_of(&free);
    // Stated at least: the lower gap wide enough alone, the upper at its least.
    let wide = lower + upper;
    let at_least = place(vec![
        stated(0, true),
        stated(0, true),
        stated(wide, true),
        stated(0, true),
    ]);
    // Pinned: the upper gap below what folding the bound into it would ask.
    let pinned = place(vec![
        stated(0, true),
        stated(upper / 2 - upper / 2 % 5, false),
        stated(lower + upper - (upper / 2 - upper / 2 % 5), false),
        stated(0, true),
    ]);
    for (name, placed) in [("at_least", &at_least), ("pinned", &pinned)] {
        assert_eq!(placed.least, free.least, "{name}: the leasts");
        assert_eq!(placed.beyond, free.beyond, "{name}: the bounds given whole");
        assert!(
            offset(placed, "n1") - offset(placed, "n3") >= bound,
            "{name}: the bound holds"
        );
    }
    assert_eq!(
        offset(&at_least, "n1") - offset(&at_least, "n2"),
        free.least[1],
        "the upper gap stays at its least"
    );
}

/// The fixture with step 6's markers ([`FixtureOptions::with_step6_markers`]).
fn step6_tech(allow_nwell_holes: bool) -> Tech {
    gf180_fixture_tech(FixtureOptions {
        with_step6_markers: true,
        allow_nwell_holes,
        ..FixtureOptions::default()
    })
}

/// A PMOS of `class`, one finger 1.2 um wide, on drain `d`, gate `g`, vdd
/// and its well, vdd.
fn pmos_of(tech: &Tech, name: &str, class: &str, d: &str) -> Device {
    mos_device(
        tech,
        name,
        class,
        Polarity::PMOS,
        [d, "g", "vdd", "vdd"],
        1200,
        1,
    )
}

/// `rows`' shapes as `finish` reads them, flat.
fn flat_shapes(rows: &Rows) -> Vec<spacing::Shape<'_>> {
    rows.shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: s.layer.as_str(),
            rect: rect_of(s.rect.as_option()),
            net: s.net.as_str(),
        })
        .collect()
}

/// Whether the rectangles `rects` are one connected piece, each touching
/// another.
fn connected(rects: &[Rect]) -> bool {
    let mut reached = vec![false; rects.len()];
    let mut stack = vec![0];
    if rects.is_empty() {
        return false;
    }
    reached[0] = true;
    while let Some(i) = stack.pop() {
        for (j, r) in rects.iter().enumerate() {
            if !reached[j] && rect_distance(rects[i], *r) == 0 {
                reached[j] = true;
                stack.push(j);
            }
        }
    }
    reached.iter().all(|r| *r)
}

/// The least distance from `r` to any of `wells`.
fn to_wells(r: Rect, wells: &[Rect]) -> i64 {
    wells
        .iter()
        .map(|w| rect_distance(*w, r))
        .min()
        .expect("a well")
}

#[test]
fn step6_a_marker_without_own_wells_or_a_space_to_wells_shares_a_core_well() {
    // `Tech` accepts mark_l, which keeps no wells of its own and gives no
    // space to n-wells, and refuses it with `own_wells`.
    let mut pdk = gf180_fixture_pdk(FixtureOptions {
        with_step6_markers: true,
        ..FixtureOptions::default()
    });
    assert!(Tech::new(pdk.clone()).is_ok());
    pdk.layout
        .get_or_insert_default()
        .mos_markers
        .iter_mut()
        .find(|m| m.layer == "mark_l")
        .expect("mark_l")
        .own_wells = true;
    let refused = Tech::new(pdk)
        .err()
        .expect("own_wells without a space to n-wells");
    assert!(
        refused.to_string().contains("own_wells") && refused.to_string().contains("nwell"),
        "{refused}"
    );

    // Core PMOS, the well's taps, class_l PMOS: one well across the three,
    // mark_l's band over the class_l row alone, crossing the well, the taps
    // outside it at mark_l's space, and `finish` passing.
    let tech = step6_tech(false);
    let placed = place_frame(
        "core_vdd_l",
        &tech,
        vec![
            pmos_of(&tech, "M1", "core", "d1"),
            pmos_of(&tech, "M2", "class_l", "d2"),
        ],
        vec![
            tx_decl("p_core", &["M1"], "up"),
            tap_decl("vdd", "vdd", "", ""),
            tx_decl("p_l", &["M2"], "down"),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("core, vdd, class_l places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let marks = |list: &[&str]| list.iter().map(|m| (*m).to_string()).collect::<Vec<_>>();
    assert_eq!(
        row_markers(rows)
            .into_iter()
            .map(|(_, m)| m)
            .collect::<Vec<_>>(),
        vec![marks(&[]), marks(&[]), marks(&["mark_l"])]
    );
    let wells = layer_rects(rows, "nwell");
    assert!(connected(&wells), "one well: {wells:?}");
    let bands = layer_rects(rows, "mark_l");
    assert_eq!(bands.len(), 1);
    assert!(
        wells
            .iter()
            .any(|w| rect_distance(*w, bands[0]) == 0 && !contains(bands[0], *w)),
        "the well crosses the band: {wells:?} {bands:?}"
    );
    let tap_space = tech.marker_space("mark_l", "tap").expect("space");
    for t in layer_rects(rows, "tap") {
        assert!(rect_distance(bands[0], t) >= tap_space, "{t:?}");
    }
    assert_bands_keep_their_spaces(&tech, rows, "mark_l", "core_vdd_l");
    assert_eq!(
        mos_markers::problems(&tech, &flat_shapes(rows)).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn step6_a_shared_well_keeps_the_largest_of_its_rows_well_figures() {
    // {A, B} PMOS, {A} PMOS and their well's taps, mark_b's n-well figures
    // above A's and the base's: the connected well keeps B's enclosure of
    // the diffusion of every row in it, the {A} row's too, and B's spaces to
    // the substrate's taps and the core NMOS outside it, though its taps
    // stand under A alone; mark_b's band over the {A, B} row, which the
    // well crosses, `finish` passing.
    let tech = step6_tech(false);
    let b_view = tech.under(["mark_a", "mark_b"]).expect("B's view");
    let enclosure = b_view.enclosure("nwell", "diff").expect("enclosure").sides;
    let to_tap = b_view.space("nwell", Some("tap")).expect("space");
    let to_diff = b_view.space("nwell", Some("diff")).expect("space");
    assert!(enclosure > tech.enclosure("nwell", "diff").expect("base").sides);
    let placed = place_frame(
        "ab_a_well",
        &tech,
        vec![
            pmos_of(&tech, "M1", "class_ab", "d1"),
            pmos_of(&tech, "M2", "class_a", "d2"),
            nmos_of(&tech, "M3", "core", "d3", "g"),
        ],
        vec![
            tx_decl("p_ab", &["M1"], "up"),
            tx_decl("p_a", &["M2"], "down"),
            tap_decl("vdd", "vdd", "", ""),
            tap_decl("vss", "vss", "", ""),
            tx_decl("n_core", &["M3"], "down"),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("AB, A, taps place: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let marks = |list: &[&str]| list.iter().map(|m| (*m).to_string()).collect::<Vec<_>>();
    assert_eq!(
        row_markers(rows)
            .into_iter()
            .map(|(_, m)| m)
            .collect::<Vec<_>>(),
        vec![
            marks(&["mark_a", "mark_b"]),
            marks(&["mark_a"]),
            marks(&["mark_a"]),
            marks(&[]),
            marks(&[]),
        ]
    );
    let wells = layer_rects(rows, "nwell");
    assert!(connected(&wells), "one well: {wells:?}");
    let well = wells.iter().fold(wells[0], |a, w| {
        Rect::new(
            a.x0.min(w.x0),
            a.y0.min(w.y0),
            a.x1.max(w.x1),
            a.y1.max(w.y1),
        )
    });
    let mut least_enclosure = i64::MAX;
    for d in layer_rects(rows, "diff") {
        if rect_distance(well, d) > 0 {
            assert!(
                to_wells(d, &wells) >= to_diff,
                "diffusion {d:?} outside the well"
            );
            continue;
        }
        let inside = (d.x0 - well.x0)
            .min(well.x1 - d.x1)
            .min(d.y0 - well.y0)
            .min(well.y1 - d.y1);
        least_enclosure = least_enclosure.min(inside);
        assert!(
            inside >= enclosure,
            "diffusion {d:?} {inside} nm inside {well:?}"
        );
    }
    // B's enclosure binds: a row stands exactly at it.
    assert_eq!(least_enclosure, enclosure);
    for t in layer_rects(rows, "tap") {
        if rect_distance(well, t) > 0 {
            assert!(to_wells(t, &wells) >= to_tap, "tap {t:?} outside the well");
        }
    }
    assert_eq!(layer_rects(rows, "mark_b").len(), 1);
    assert_eq!(
        mos_markers::problems(&tech, &flat_shapes(rows)).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn step6_rings_read_their_connected_wells_figures_both_ways_round() {
    let tech = step6_tech(true);
    let b_view = tech.under(["mark_a", "mark_b"]).expect("B's view");
    let to_tap = b_view.space("nwell", Some("tap")).expect("space");
    let a_view = tech.under(["mark_a"]).expect("A's view");
    assert!(to_tap > a_view.space("nwell", Some("tap")).expect("A's space"));
    let substrate_taps = |rows: &Rows| -> Vec<Rect> {
        rows.shapes
            .iter()
            .filter(|s| s.layer == "tap" && s.net == "vss")
            .map(|s| rect_of(s.rect.as_option()))
            .collect()
    };
    // A ring of a well's taps around a ring of the substrate's around {A}
    // NMOS, and an {A, B} PMOS row below the outer ring, its well joined to
    // the annulus: the inner ring's taps stand from the annulus at B's space,
    // the connected well's, where the ring's own view, A's, asks less.
    let placed = place_frame(
        "a_ring_ab_row",
        &tech,
        vec![
            nmos_of(&tech, "M1", "class_a", "d1", "g1"),
            pmos_of(&tech, "M2", "class_ab", "d2"),
        ],
        vec![
            tap_decl("outer_top", "vdd", "outer", "inner"),
            tap_decl("inner_top", "vss", "inner", ""),
            tx_decl("n_a", &["M1"], "down"),
            tap_decl("inner_bot", "vss", "inner", ""),
            tap_decl("outer_bot", "vdd", "outer", "inner"),
            tx_decl("p_ab", &["M2"], "down"),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("A rings, AB row place: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let wells = layer_rects(rows, "nwell");
    assert!(wells.len() >= 4, "the annulus: {wells:?}");
    for t in substrate_taps(rows) {
        assert!(to_wells(t, &wells) >= to_tap, "inner ring's tap {t:?}");
    }
    assert_eq!(
        mos_markers::problems(&tech, &flat_shapes(rows)).unwrap(),
        Vec::<String>::new()
    );

    // A ring of the substrate's taps around a ring of a well's taps around
    // {A, B} PMOS, a core NMOS below it on the outer ring's taps: the outer
    // ring, outside the well, stands from it at B's space to taps.
    let placed = place_frame(
        "substrate_ring_around_well_ring",
        &tech,
        vec![
            pmos_of(&tech, "M1", "class_ab", "d1"),
            nmos_of(&tech, "M2", "core", "d2", "g"),
        ],
        vec![
            tap_decl("outer_top", "vss", "outer", "inner"),
            tap_decl("inner_top", "vdd", "inner", ""),
            tx_decl("p_ab", &["M1"], "down"),
            tap_decl("inner_bot", "vdd", "inner", ""),
            tap_decl("outer_bot", "vss", "outer", "inner"),
            tx_decl("n_core", &["M2"], "down"),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("substrate ring around a well ring places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let wells = layer_rects(rows, "nwell");
    let nearest = substrate_taps(rows)
        .into_iter()
        .map(|t| to_wells(t, &wells))
        .min()
        .expect("the outer ring's taps");
    assert!(
        nearest >= to_tap,
        "the outer ring {nearest} nm from the well"
    );
}

#[test]
fn step6_frames_beside_a_mixed_frame_keep_its_core_wells_base_space() {
    // mark_s's n-well space below the base's: a mixed frame of class_s and
    // core PMOS, its well's figures the base's for its core row, beside a
    // frame of class_s alone, whose view gives mark_s's smaller figure, and
    // beside another mixed frame. Each two wells of two frames stand at the
    // larger of their figures, the base's 1.4 um where a core row's well
    // faces: a search that read the frames' union view would have stopped
    // short of it and stood them nearer.
    let mut pdk = gf180_fixture_pdk(FixtureOptions {
        with_step6_markers: true,
        ..FixtureOptions::default()
    });
    pdk.layout
        .get_or_insert_default()
        .mos_markers
        .iter_mut()
        .find(|m| m.layer == "mark_s")
        .expect("mark_s")
        .layers
        .push(MarkerLayer {
            name: "nwell".to_string(),
            min_space_nm: 600,
            ..Default::default()
        });
    let tech = Tech::new(pdk).expect("the fixture");
    let base = tech.space("nwell", None).expect("base");
    let small = tech
        .under(["mark_s"])
        .expect("S's view")
        .space("nwell", None)
        .expect("S's");
    assert!(small < base, "{small} {base}");
    let frame = |name: &str, rows: Vec<DeclaredRow>| DeclaredFrame {
        name: name.into(),
        rows,
        ..Default::default()
    };
    let devices = vec![
        pmos_of(&tech, "M1", "core", "d1"),
        pmos_of(&tech, "M2", "class_s", "d2"),
        pmos_of(&tech, "M3", "class_s", "d3"),
        pmos_of(&tech, "M4", "core", "d4"),
        pmos_of(&tech, "M5", "class_s", "d5"),
    ];
    let (package, _) = frame_inputs("mixed_beside_s", devices, Vec::new(), Vec::new());
    let declarations = Declarations {
        frames: vec![
            frame(
                "f1",
                vec![
                    tx_decl("p_core1", &["M1"], "up"),
                    tx_decl("p_s1", &["M2"], "down"),
                    tap_decl("vdd1", "vdd", "", ""),
                ],
            ),
            frame(
                "f2",
                vec![
                    tx_decl("p_s2", &["M3"], "down"),
                    tap_decl("vdd2", "vdd", "", ""),
                ],
            ),
            frame(
                "f3",
                vec![
                    tx_decl("p_core3", &["M4"], "up"),
                    tx_decl("p_s3", &["M5"], "down"),
                    tap_decl("vdd3", "vdd", "", ""),
                ],
            ),
        ],
        align: str_val("bottom"),
        ..Default::default()
    };
    let placed = place_decls(
        "mixed_beside_s",
        &tech,
        &package,
        &declarations,
        &Statements::default(),
        rows_placing::Carried::default(),
    )
    .unwrap_or_else(|e| panic!("the frames place: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let mut wells = layer_rects(rows, "nwell");
    wells.sort_by_key(|w| w.x0);
    let mut gaps = Vec::new();
    for (i, a) in wells.iter().enumerate() {
        for b in &wells[i + 1..] {
            if b.x0 >= a.x1 && b.y0 < a.y1 && a.y0 < b.y1 {
                gaps.push(b.x0 - a.x1);
            }
        }
    }
    // The base's space binds where a mixed frame's core well faces.
    assert_eq!(gaps.iter().min(), Some(&base), "{gaps:?}");
    for g in &gaps {
        assert!(
            *g >= base,
            "two frames' wells {g} nm apart, below the base's {base}: {wells:?}"
        );
    }
}

#[test]
fn step6_the_tap_distance_is_measured_where_the_leasts_stand_the_rows() {
    let tech = gf180_fixture_tech(FixtureOptions {
        mark_c_space_nm: 3000,
        ..FixtureOptions::default()
    });
    let offset = |rows: &Rows, name: &str| {
        rows.rows
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.offset)
            .expect("row")
    };
    // Two wells apart beyond a neighbour, the substrate's taps between them:
    // the wells' space is given whole, the leasts are the neighbours' own,
    // and the reaches, measured where the leasts stand the rows, are the
    // same whether the taps between stand at their leasts or are pushed
    // 300 nm down by a stated gap; each placement holds them.
    let wells_devices = || {
        vec![
            pmos_of(&tech, "M1", "thick_oxide", "d1"),
            pmos_of(&tech, "M2", "core", "d2"),
            nmos_of(&tech, "M3", "core", "d3", "g"),
        ]
    };
    let wells_rows = || {
        vec![
            tx_decl("p1", &["M1"], "down"),
            tap_decl("vdd1", "vdd", "", ""),
            tap_decl("vss", "vss", "", ""),
            tx_decl("p2", &["M2"], "up"),
            tap_decl("vdd2", "vdd", "", ""),
            tx_decl("n3", &["M3"], "down"),
            tap_decl("vss2", "vss", "", ""),
        ]
    };
    let place = |gaps: Vec<StatedGap>| {
        place_frame_gaps(
            "wells_apart",
            &tech,
            wells_devices(),
            wells_rows(),
            gaps,
            &Statements::default(),
        )
        .unwrap_or_else(|e| panic!("the wells place: {e:?}"))
        .placed
        .rows
        .into_option()
        .expect("rows")
    };
    let free = place(Vec::new());
    let wells_bound = free
        .beyond
        .iter()
        .find(|a| a.lower == "p2" && a.upper == "vdd1")
        .unwrap_or_else(|| panic!("the wells' bound: {:?}", free.beyond))
        .clone();
    let env = |rows: &Rows, name: &str| {
        rect_of(
            rows.rows
                .iter()
                .find(|r| r.name == name)
                .expect("row")
                .envelope
                .as_option(),
        )
    };
    let above_vss = env(&free, "vdd1").y0 - env(&free, "vss").y1;
    let mut gaps = vec![stated(0, true); 6];
    gaps[1] = stated(above_vss + 300, true);
    let pushed = place(gaps);
    assert!(
        offset(&pushed, "vss")
            < offset(&free, "vss") - offset(&free, "vdd1") + offset(&pushed, "vdd1"),
        "the taps between pushed down"
    );
    for (name, rows) in [("free", &free), ("pushed", &pushed)] {
        assert_eq!(rows.least, free.least, "{name}: the leasts");
        assert_eq!(rows.beyond, free.beyond, "{name}: the bounds given whole");
        assert_eq!(rows.reaches, free.reaches, "{name}: the reaches");
        assert!(
            offset(rows, "vdd1") - offset(rows, "p2") >= wells_bound.least,
            "{name}: the wells' space"
        );
    }

    // A core NMOS between two rows of the substrate's taps, between two
    // runs of class_c whose bands' bound lets the gaps beside it spread
    // either way: stood nearer the lower taps, then nearer the upper, by a
    // stated gap, the reaches are the same, measured where the leasts stand
    // the rows, and each placement holds them, the nearer tap row changing.
    // (A gap stated 1.5 um beside the core row stands it nearer the other.)
    // mark_c's own space, 8 um, past what the taps and the core row leave.
    let tech = gf180_fixture_tech(FixtureOptions {
        mark_c_space_nm: 8000,
        ..FixtureOptions::default()
    });
    let between_devices = || {
        vec![
            nmos_of(&tech, "M1", "class_c", "d1", "g"),
            nmos_of(&tech, "M2", "core", "d2", "g"),
            nmos_of(&tech, "M3", "class_c", "d3", "g"),
        ]
    };
    let between_rows = || {
        vec![
            tx_decl("c1", &["M1"], "down"),
            tap_decl("vss_a", "vss", "", ""),
            tx_decl("n_core", &["M2"], "down"),
            tap_decl("vss_b", "vss", "", ""),
            tx_decl("c2", &["M3"], "up"),
        ]
    };
    let place = |gaps: Vec<StatedGap>| {
        place_frame_gaps(
            "between",
            &tech,
            between_devices(),
            between_rows(),
            gaps,
            &Statements::default(),
        )
        .unwrap_or_else(|e| panic!("the taps around the core row place: {e:?}"))
        .placed
        .rows
        .into_option()
        .expect("rows")
    };
    let free = place(Vec::new());
    assert!(
        free.beyond.iter().any(|a| a.reason.contains("mark_c")),
        "the bands' bound beyond a neighbour: {:?}",
        free.beyond
    );
    // The gaps top to bottom: c1 to vss_a, vss_a to the core row, the core
    // row to vss_b, vss_b to c2; widening the second stands the core row
    // nearer the lower taps, the third nearer the upper.
    let spread = |nearer_lower: bool| {
        let mut gaps = vec![stated(0, true); 4];
        gaps[if nearer_lower { 1 } else { 2 }] = stated(1500, true);
        place(gaps)
    };
    let (low, high) = (spread(true), spread(false));
    let nearer_upper = |rows: &Rows| {
        offset(rows, "vss_a") - offset(rows, "n_core")
            < offset(rows, "n_core") - offset(rows, "vss_b")
    };
    assert!(!nearer_upper(&low), "stood nearer the lower taps");
    assert!(nearer_upper(&high), "stood nearer the upper taps");
    for (name, rows) in [("low", &low), ("high", &high)] {
        assert_eq!(rows.least, free.least, "{name}: the leasts");
        assert_eq!(rows.reaches, free.reaches, "{name}: the reaches");
    }
}

#[test]
fn step6_a_mixed_frames_ring_is_drawn_by_the_view_that_sized_it() {
    // Dualgate's taps at least 1.5 um wide, past what a column's contacts
    // ask: a ring around a thick NMOS in a frame with a core row draws its
    // columns at that width, the width that sized them and that the ring's
    // record gives, not the base view's.
    let tech = gf180_fixture_tech(FixtureOptions {
        tap_min_width_nm: 1500,
        ..FixtureOptions::default()
    });
    let thick = tech.under(["dualgate"]).expect("Dualgate's view");
    assert_eq!(thick.width("tap").expect("width"), 1500);
    assert!(tech.width("tap").expect("width") < 1500);
    let placed = place_frame(
        "ring_in_mixed",
        &tech,
        vec![
            nmos_of(&tech, "M1", "core", "d1", "g1"),
            nmos_of(&tech, "M2", "thick_oxide", "d2", "g2"),
        ],
        vec![
            tx_decl("n_core", &["M1"], "up"),
            tap_decl("vss", "vss", "", ""),
            tap_decl("g_top", "vss", "g", ""),
            tx_decl("n_thick", &["M2"], "down"),
            tap_decl("g_bottom", "vss", "g", ""),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("a ring in a mixed frame places: {e:?}"));
    let (ring,) = match placed.placed.rings.as_slice() {
        [ring] => (ring,),
        other => panic!("one ring: {other:?}"),
    };
    let rows = placed.placed.rows.as_option().expect("rows");
    let taps = layer_rects(rows, "tap");
    for column in [&ring.left, &ring.right] {
        let column = rect_of(column.as_option());
        assert_eq!(
            column.x1 - column.x0,
            1500,
            "the recorded column {column:?}"
        );
        assert!(
            taps.iter()
                .any(|t| t.x0 == column.x0 && t.x1 == column.x1 && t.y1 - t.y0 > 1500),
            "a drawn column at {column:?}: {taps:?}"
        );
    }
}

#[test]
fn step6_the_source_taps_least_charges_no_outside_well_within_a_shared_well() {
    // A class_l PMOS, its source off its body, above its well's core taps
    // and a core PMOS, all in one well, drawn and finished, and read by the
    // source taps' check (`signoff_cells`), whose least distance at which
    // the rows stack a tap row beside a row reads the pair alone
    // (`Redrawing::least`, `rows::runs::pair_gap`). mark_l, which keeps no
    // wells of its own, given a space to n-wells, and then also a lowered
    // enclosure of diffusion: the well that the two share crosses its band
    // and keeps nothing from it, so the least is no more than where the
    // rows stacked the taps, the source's distance to them.
    for lowered in [false, true] {
        let mut pdk = gf180_fixture_pdk(FixtureOptions {
            with_step6_markers: true,
            ..FixtureOptions::default()
        });
        let mark_l = pdk
            .layout
            .get_or_insert_default()
            .mos_markers
            .iter_mut()
            .find(|m| m.layer == "mark_l")
            .expect("mark_l");
        mark_l.outside.push(MarkerSpace {
            layer: "nwell".to_string(),
            space_nm: 300,
            ..Default::default()
        });
        if lowered {
            mark_l.rules.push(Rule {
                layer: "nwell".to_string(),
                other: "diff".to_string(),
                enclosure_nm: Some(200),
                ..Default::default()
            });
        }
        let descriptor = pdk.encode_to_vec();
        let tech = Tech::new(pdk).expect("the fixture");
        let p = |name: &str, class: &str, k: u8| {
            mos_device(
                &tech,
                name,
                class,
                Polarity::PMOS,
                [&format!("d{k}"), &format!("g{k}"), &format!("s{k}"), "vdd"],
                1200,
                1,
            )
        };
        let tag = if lowered {
            "shared_lowered"
        } else {
            "shared_well"
        };
        let (package, declarations) = frame_inputs(
            tag,
            vec![p("M1", "class_l", 1), p("M2", "core", 2)],
            vec![
                tx_decl("p_l", &["M1"], "down"),
                tap_decl("vdd", "vdd", "", ""),
                tx_decl("p_core", &["M2"], "up"),
            ],
            Vec::new(),
        );
        let drawn = draw_and_finish_frame(tag, tech.clone(), package, declarations, &|_| {
            Graph::default()
        });
        let file = |flag: &str| {
            drawn
                .files
                .iter()
                .find(|(f, _)| *f == flag)
                .map(|(_, bytes)| bytes.clone())
                .unwrap_or_else(|| panic!("{tag}: no {flag}"))
        };
        let cells = signoff_cells::Cells::read(file("--cells"), file("--circuit"), &descriptor)
            .unwrap_or_else(|e| panic!("{tag}: the cells read: {e:?}"));
        let sources = cells
            .sources()
            .unwrap_or_else(|e| panic!("{tag}: the sources: {e:?}"));
        let source = sources
            .iter()
            .find(|s| s.device == "M1")
            .unwrap_or_else(|| panic!("{tag}: M1's source: {sources:?}"));
        assert!(source.tap.is_some(), "{tag}: {source:?}");
        assert!(
            source.least as f64 <= source.distance + 1.0,
            "{tag}: the least {} past the distance at which the rows stacked the taps, {}",
            source.least,
            source.distance
        );
    }
}

#[test]
fn step6_rows_beside_an_annulus_keep_from_its_edge_as_drawn() {
    // The n-well's least width 3 um, so that a core ring around a ring's
    // annulus, under no band, grows its caps past the well's enclosure of
    // its outer taps, in a frame with a thick row: a core NMOS below it
    // keeps the n-well's space to diffusion from the cap as drawn, and a
    // separate core well below that the n-well's space.
    let mut pdk = gf180_fixture_pdk(FixtureOptions {
        allow_nwell_holes: true,
        ..FixtureOptions::default()
    });
    let least = 3000;
    pdk.layout
        .get_or_insert_default()
        .layers
        .iter_mut()
        .find(|l| l.name == "nwell")
        .expect("nwell")
        .min_width_nm = least;
    let tech = Tech::new(pdk).expect("the fixture");
    let placed = place_frame(
        "annulus_beside",
        &tech,
        vec![
            nmos_of(&tech, "M0", "thick_oxide", "d0", "g0"),
            nmos_of(&tech, "M1", "core", "d1", "g1"),
            nmos_of(&tech, "M2", "core", "d2", "g2"),
            pmos_of(&tech, "M3", "core", "d3"),
        ],
        vec![
            tx_decl("n_t", &["M0"], "down"),
            tap_decl("vss_t", "vss", "", ""),
            tap_decl("outer_top", "vdd", "outer", "inner"),
            tap_decl("inner_top", "vss", "inner", ""),
            tx_decl("n_c1", &["M1"], "down"),
            tap_decl("inner_bot", "vss", "inner", ""),
            tap_decl("outer_bot", "vdd", "outer", "inner"),
            tx_decl("n_core", &["M2"], "down"),
            tap_decl("vss2", "vss", "", ""),
            tx_decl("p_core", &["M3"], "up"),
            tap_decl("vdd2", "vdd", "", ""),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("an annulus above core rows places: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    let wells = layer_rects(rows, "nwell");
    let lowest = wells.iter().map(|w| w.y0).min().expect("wells");
    let separate: Vec<Rect> = wells.iter().copied().filter(|w| w.y0 == lowest).collect();
    let annulus: Vec<Rect> = wells.iter().copied().filter(|w| w.y0 != lowest).collect();
    assert!(annulus.len() >= 4, "{wells:?}");
    let cap = annulus.iter().map(|w| w.y0).min().expect("a cap");
    let bottom_cap = annulus
        .iter()
        .filter(|w| w.y0 == cap)
        .map(|w| w.y1 - w.y0)
        .max()
        .expect("a cap");
    assert!(
        bottom_cap >= least,
        "the annulus grown to its least width: {annulus:?}"
    );
    let to_diff = tech.space("nwell", Some("diff")).expect("space");
    let core_diff: Vec<Rect> = layer_rects(rows, "diff")
        .into_iter()
        .filter(|d| d.y1 <= cap && separate.iter().all(|w| rect_distance(*w, *d) > 0))
        .collect();
    assert!(!core_diff.is_empty(), "the core NMOS's diffusion");
    // The well's space binds there: the stacking stood the NMOS from the cap
    // as drawn, where from the well's enclosure of the taps alone it would
    // stand inside it.
    assert_eq!(
        core_diff.iter().map(|d| to_wells(*d, &annulus)).min(),
        Some(to_diff)
    );
    for d in &core_diff {
        assert!(
            to_wells(*d, &annulus) >= to_diff,
            "core diffusion {d:?} {} nm from the annulus, below {to_diff}",
            to_wells(*d, &annulus)
        );
    }
    let space = tech.space("nwell", None).expect("space");
    for w in &separate {
        assert!(
            to_wells(*w, &annulus) >= space,
            "the separate well {} nm from the annulus, below {space}",
            to_wells(*w, &annulus)
        );
    }
}

#[test]
fn step6_rows_beside_a_shared_well_annulus_keep_from_its_grown_cap() {
    // Same-well PMOS row outside a ring-around-a-ring's lower cap (`outer_bot`)
    // when the annulus grows to a 5.4 um minimum well width: both an exterior
    // core NMOS below the shared-well PMOS row and a separate core well below
    // that (at base 1.4 um and raised 3.5 um well space) must keep full
    // clearance from the annulus cap's actual bottom edge.
    for well_space in [1400, 3500] {
        let mut pdk = gf180_fixture_pdk(FixtureOptions {
            allow_nwell_holes: true,
            ..FixtureOptions::default()
        });
        let least = 5400;
        let nwell = pdk
            .layout
            .get_or_insert_default()
            .layers
            .iter_mut()
            .find(|l| l.name == "nwell")
            .expect("nwell");
        nwell.min_width_nm = least;
        nwell.min_space_nm = well_space;
        let tech = Tech::new(pdk).expect("the fixture");
        let placed = place_frame(
            "annulus_shared_well",
            &tech,
            vec![
                nmos_of(&tech, "M0", "thick_oxide", "d0", "g0"),
                nmos_of(&tech, "M1", "core", "d1", "g1"),
                pmos_of(&tech, "M4", "core", "d4"),
                nmos_of(&tech, "M2", "core", "d2", "g2"),
                pmos_of(&tech, "M3", "core", "d3"),
            ],
            vec![
                tx_decl("n_t", &["M0"], "down"),
                tap_decl("vss_t", "vss", "", ""),
                tap_decl("outer_top", "vdd", "outer", "inner"),
                tap_decl("inner_top", "vss", "inner", ""),
                tx_decl("n_c1", &["M1"], "down"),
                tap_decl("inner_bot", "vss", "inner", ""),
                tap_decl("outer_bot", "vdd", "outer", "inner"),
                tx_decl("p_share", &["M4"], "up"),
                tx_decl("n_core", &["M2"], "down"),
                tap_decl("vss2", "vss", "", ""),
                tx_decl("p_core", &["M3"], "up"),
                tap_decl("vdd2", "vdd", "", ""),
            ],
            &Statements::default(),
        )
        .unwrap_or_else(|e| panic!("shared-well annulus (space={well_space}) places: {e:?}"));
        let rows = placed.placed.rows.as_option().expect("rows");
        let wells = layer_rects(rows, "nwell");
        let lowest = wells.iter().map(|w| w.y0).min().expect("wells");
        let separate: Vec<Rect> = wells.iter().copied().filter(|w| w.y0 == lowest).collect();
        let annulus: Vec<Rect> = wells.iter().copied().filter(|w| w.y0 != lowest).collect();
        assert!(annulus.len() >= 4, "{wells:?}");
        let cap = annulus.iter().map(|w| w.y0).min().expect("a cap");
        let to_diff = tech.space("nwell", Some("diff")).expect("space");
        let core_diff: Vec<Rect> = layer_rects(rows, "diff")
            .into_iter()
            .filter(|d| d.y1 <= cap && separate.iter().all(|w| rect_distance(*w, *d) > 0))
            .collect();
        assert!(!core_diff.is_empty(), "core NMOS diffusion below cap");
        for d in &core_diff {
            assert!(
                to_wells(*d, &annulus) >= to_diff,
                "space={well_space}: core diffusion {d:?} {} nm from grown cap, below {to_diff}",
                to_wells(*d, &annulus)
            );
        }
        for w in &separate {
            assert!(
                to_wells(*w, &annulus) >= well_space,
                "space={well_space}: separate well {} nm from grown cap, below {well_space}",
                to_wells(*w, &annulus)
            );
        }
    }
}

#[test]
fn step6_ringless_mixed_frame_places_without_nwell_min_width() {
    // A ringless mixed all-NMOS frame draws no n-well annulus, so it must not
    // require `nwell.min_width_nm` to be set.
    let mut pdk = gf180_fixture_pdk(FixtureOptions::default());
    pdk.layout
        .get_or_insert_default()
        .layers
        .iter_mut()
        .find(|l| l.name == "nwell")
        .expect("nwell")
        .min_width_nm = 0;
    let tech = Tech::new(pdk).expect("fixture without nwell min_width_nm");
    let placed = place_frame(
        "ringless_no_nwell_width",
        &tech,
        vec![
            nmos_of(&tech, "M0", "thick_oxide", "d0", "g0"),
            nmos_of(&tech, "M1", "core", "d1", "g1"),
        ],
        vec![
            tx_decl("n_thick", &["M0"], "down"),
            tap_decl("vss", "vss", "", ""),
            tx_decl("n_core", &["M1"], "down"),
        ],
        &Statements::default(),
    )
    .unwrap_or_else(|e| panic!("ringless mixed frame places without nwell width: {e:?}"));
    let rows = placed.placed.rows.as_option().expect("rows");
    assert_eq!(layer_rects(rows, "dualgate").len(), 1);
}
