// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, HashMap};

use geometry::Rect;
use tech::Tech;

use super::{QUADTREE_COARSE_LOG2, RootAnchorOverride, build_piece_features, build_quadtree};
use crate::figures::{Period, over_periods};
use crate::measuring::{Entering, Solved, measure_entering};
use crate::mesh::coords::Dyadic;
use crate::mesh::ortho::{OrthoBudget, RootGraph};
use crate::mesh::pruning::{MAX_PRUNE_SCAN, MAX_PRUNE_WITNESSES, WitnessIndex};
use crate::mesh::union_sweep::build_piece_union;
use crate::mesh::{
    Axis, DiagonalBudget, LayerSections, MOST_CELLS, MeshSize, Span, meshed, meshed_raw_for_test,
};
use crate::worst::{Matrix, ROUNDING, TIES};
use crate::{Amount, Cell, CutRule, Face, Network, Pin, Raised, Rules, Shape, networks};

fn dyadic_int(n: u64) -> Option<Dyadic> {
    MeshSize::int(n).into_dyadic().expect("dyadic")
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn shape(layer: &str, r: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: r,
        net: net.into(),
    }
}

fn gf180_tech() -> Tech {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor");
    Tech::new(pdk).expect("gf180mcuD's rules")
}

fn rules_of(tech: &Tech, cell: &Cell) -> Rules {
    let wires: Vec<String> = tech.wires().into_iter().map(String::from).collect();
    let mut cuts = HashMap::new();
    for s in cell.shapes.iter().filter(|s| !s.net.is_empty()) {
        if tech.is_cut(&s.layer) {
            let cut = tech.cut(&s.layer).expect("a cut");
            cuts.insert(
                s.layer.to_string(),
                CutRule {
                    below: cut.below.clone(),
                    above: cut.above.clone(),
                    space_nm: cut.space_nm,
                    array_space_nm: cut.array_space_nm,
                },
            );
        }
    }
    let min_width_nm = wires
        .iter()
        .map(|w| (w.clone(), tech.layer(w).expect("wire").min_width_nm))
        .collect();
    Rules {
        wires,
        node_layers: tech::NODE_LAYERS.iter().map(|l| l.to_string()).collect(),
        cuts,
        min_width_nm,
    }
}

fn unit_rules(min_width_nm: i64) -> Rules {
    Rules {
        wires: vec!["m1".into(), "m2".into(), "m3".into()],
        node_layers: vec!["diff".into(), "tap".into(), "poly".into()],
        cuts: HashMap::from([
            (
                "contact".into(),
                CutRule {
                    below: vec!["diff".into(), "tap".into(), "poly".into()],
                    above: "m1".into(),
                    space_nm: 250,
                    array_space_nm: 280,
                },
            ),
            (
                "via1".into(),
                CutRule {
                    below: vec!["m1".into()],
                    above: "m2".into(),
                    space_nm: 260,
                    array_space_nm: 360,
                },
            ),
            (
                "via2".into(),
                CutRule {
                    below: vec!["m2".into()],
                    above: "m3".into(),
                    space_nm: 260,
                    array_space_nm: 360,
                },
            ),
        ]),
        min_width_nm: HashMap::from([
            ("m1".into(), min_width_nm),
            ("m2".into(), min_width_nm),
            ("m3".into(), min_width_nm),
        ]),
    }
}

type RawLayerReadouts = (Vec<(Span, f64)>, Vec<(String, f64, f64, f64)>);

/// Solves a single-net DC injection (`injected_ma` split uniformly across
/// `face_key` by contact area) with the chosen exit grounded and given edge
/// conductances `g`, returning each section's `(span, signed_current_mA)` and
/// each cut's `(layer, x_nm, y_nm, signed_current_mA)`.
fn solve_with_conductances(
    net: &Network,
    face_key: i64,
    injected_ma: f64,
    grounded: &[usize],
    g: &[f64],
) -> RawLayerReadouts {
    let member = vec![true; net.nodes];
    let comp: Vec<usize> = (0..net.nodes).collect();
    let solved = Solved::of(net, &comp, &member, grounded, g).expect("solved");

    let contacts = net
        .contacts
        .iter()
        .find(|(k, _)| *k == face_key)
        .expect("face key present");
    let total_w: f64 = contacts
        .1
        .iter()
        .map(|(_, a)| match *a {
            Amount::Int(v) => v as f64,
            Amount::Float(v) => v,
        })
        .sum();
    let mut rhs = vec![vec![0.0]; net.nodes];
    for (node, a) in &contacts.1 {
        let w = match *a {
            Amount::Int(v) => v as f64,
            Amount::Float(v) => v,
        };
        rhs[*node as usize][0] += injected_ma * w / total_w;
    }
    let all_nodes: Vec<i64> = (0..net.nodes as i64).collect();
    let pot = solved.potentials(&all_nodes, &rhs).expect("potentials");
    let mut edge_i = vec![0.0; net.a.len()];
    for e in 0..net.a.len() {
        let (a, b) = (net.a[e] as usize, net.b[e] as usize);
        edge_i[e] = g[e] * (solved.potential(&pot, a, 0) - solved.potential(&pot, b, 0));
    }
    let mut sec_i = vec![0.0; net.sections.len()];
    for k in 0..net.rows.len() {
        let r = net.rows[k] as usize;
        let f = net.columns[k] as usize;
        sec_i[r] += f64::from(net.sign(k)) * edge_i[net.cuts.len() + f];
    }
    let sections = net
        .sections
        .iter()
        .zip(sec_i)
        .map(|(s, cur)| (s.span, cur))
        .collect();
    let cuts = net
        .cuts
        .iter()
        .enumerate()
        .map(|(c, cut)| (cut.layer.clone(), cut.x_nm, cut.y_nm, edge_i[c]))
        .collect();
    (sections, cuts)
}

fn solve_section_and_cut_currents_ma(
    net: &Network,
    face_key: i64,
    injected_ma: f64,
) -> RawLayerReadouts {
    let g: Vec<f64> = (0..net.a.len())
        .map(|e| {
            if e < net.cuts.len() {
                1.0
            } else {
                net.face_factor[e - net.cuts.len()]
            }
        })
        .collect();
    let grounded: Vec<usize> = net.pins[0][0].nodes.iter().map(|&n| n as usize).collect();
    solve_with_conductances(net, face_key, injected_ma, &grounded, &g)
}

/// Solves a single-net DC injection (`injected_ma` split uniformly across
/// `face_key` by contact area) with the first pin's middle exit grounded,
/// returning each section's `(span, signed_current_mA)`.
fn solve_section_currents_ma(net: &Network, face_key: i64, injected_ma: f64) -> Vec<(Span, f64)> {
    solve_section_and_cut_currents_ma(net, face_key, injected_ma).0
}

/// Close opposite-side stubs (`0.5 um` wide, `0.5 um` apart) on a `10 um` bus:
/// final-root coboundary completion captures the full current between them
/// within `< 1%`.
#[test]
fn close_opposite_side_stubs_coboundary_captures_exact_current() {
    let cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 10_000, 10_000), "a"),
            shape("m1", rect(4_000, 10_000, 4_500, 12_000), "a"),
            shape("m1", rect(5_000, -2_000, 5_500, 0), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(5_000, -2_000, 5_500, -1_500),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(4_000, 11_500, 4_500, 12_000),
        }],
    };
    let rules = unit_rules(230);
    let nets = networks(&cell, &rules, MeshSize::UNIT, 3.0, None).expect("networks");
    let currents = solve_section_currents_ma(&nets[0], 1, 1.0);
    let between: Vec<(Span, f64)> = currents
        .iter()
        .copied()
        .filter(|(span, _)| match *span {
            Span::Axis {
                axis: Axis::X,
                at,
                low,
                high,
            } => (4_500.0..=5_000.0).contains(&at) && low <= 0 && high >= 10_000,
            _ => false,
        })
        .collect();
    assert!(
        !between.is_empty(),
        "expected vertical coboundary cross-sections between opposite stubs"
    );
    for (span, cur) in &between {
        assert!(
            (cur.abs() - 1.0).abs() < 0.01,
            "section {span:?} measured {cur} mA instead of 1.0 mA"
        );
    }
}

/// Ring arm chords (`[0,12]^2 \ [4,8]^2`), T-junction tied-cell north face
/// (`([-3,5]x[0,2]) U ([-3,0]x[2,4])`), full-width compact cuts straddling a
/// chord (interior and flush-end), and pin-merged cells on a chord.
#[test]
fn ring_arm_t_junction_compact_cut_and_pin_merged_chords() {
    // 1. Ring `[0, 12]^2 \ [4, 8]^2` emits local arm chords (span length 4) on
    // each arm without treating them as disconnected global cuts.
    let ring = [
        rect(0, 0, 12, 4),
        rect(0, 8, 12, 12),
        rect(0, 4, 4, 8),
        rect(8, 4, 12, 8),
    ];
    let ring_mesh = meshed(&ring, MeshSize::int(2), 3.0, &[], MOST_CELLS).expect("ring mesh");
    let arm_sections: Vec<Span> = ring_mesh
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| {
            matches!(
                *s,
                Span::Axis {
                    axis: Axis::X,
                    at,
                    low,
                    high,
                } if (at - 6.0).abs() < 1e-9
                    && ((low == 0 && high == 4) || (low == 8 && high == 12))
            )
        })
        .collect();
    assert_eq!(
        arm_sections.len(),
        2,
        "expected both top and bottom ring arm chords: {arm_sections:?}"
    );

    // 2. T-junction `([-3, 5] x [0, 2]) U ([-3, 0] x [2, 4])` with a source on
    // the north arm and exit on the east arm: `{C_L, C_H}` must not collapse
    // across the transverse north face, and the east-arm chord measures 1.0 mA.
    let t_cell = Cell {
        shapes: vec![
            shape("m1", rect(-3, 0, 5, 2), "a"),
            shape("m1", rect(-3, 2, 0, 4), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(4, 0, 5, 2),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(-3, 3, 0, 4),
        }],
    };
    let t_nets = networks(&t_cell, &unit_rules(2), MeshSize::UNIT, 3.0, None).expect("T-junction");
    let t_currents = solve_section_currents_ma(&t_nets[0], 1, 1.0);
    let east_arm: Vec<f64> = t_currents
        .iter()
        .filter_map(|(s, c)| match *s {
            Span::Axis {
                axis: Axis::X,
                at,
                low,
                high,
            } if (0.0..=3.0).contains(&at) && low == 0 && high == 2 => Some(c.abs()),
            _ => None,
        })
        .collect();
    assert!(
        !east_arm.is_empty(),
        "expected east-arm sections on T-junction"
    );
    assert!(
        east_arm.iter().all(|&c| (c - 1.0).abs() < 1e-6),
        "T-junction east arm currents must match KCL 1.0 mA: {east_arm:?}"
    );

    // 3. Full-width compact cut straddling a chord (interior and flush-end):
    // flanking interior `∂B` chords capture exact wire current while shorted
    // interior faces inside the cut are excluded cleanly.
    for (cut_x0, cut_x1) in [(400, 800), (0, 400)] {
        let bus_cell = Cell {
            shapes: vec![
                shape("m1", rect(0, 0, 1200, 400), "a"),
                shape("m2", rect(0, 0, 1200, 400), "a"),
                shape("via1", rect(cut_x0, 0, cut_x1, 400), "a"),
            ],
            pins: vec![Pin {
                net: "a".into(),
                layer: "m2".into(),
                rect: rect(1000, 0, 1200, 400),
            }],
            faces: vec![Face {
                key: 1,
                plate: 0,
                layer: "m1".into(),
                rect: rect(1000, 0, 1200, 400),
            }],
        };
        let bus_nets =
            networks(&bus_cell, &unit_rules(200), MeshSize::UNIT, 3.0, None).expect("bus");
        let bus_cur = solve_section_currents_ma(&bus_nets[0], 1, 1.0);
        let flanking_m1: Vec<f64> = bus_nets[0]
            .sections
            .iter()
            .zip(bus_cur.iter())
            .filter_map(|(sec, (_, c))| match sec.span {
                Span::Axis {
                    axis: Axis::X, at, ..
                } if sec.layer == "m1" && (at - cut_x1 as f64).abs() < 1e-9 => Some(c.abs()),
                _ => None,
            })
            .collect();
        assert!(
            !flanking_m1.is_empty() && flanking_m1.iter().all(|&c| (c - 1.0).abs() < 1e-6),
            "cut [{cut_x0}, {cut_x1}] flanking ∂B chord must measure 1.0 mA: {flanking_m1:?}"
        );
    }

    // 4. Pin-merged cells on a chord: a pin centered on `x = 500` merges cells
    // across the chord while remaining measurable on flanking sections.
    let pin_chord = Cell {
        shapes: vec![shape("m1", rect(0, 0, 1000, 200), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(450, 0, 550, 200),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 100, 200),
        }],
    };
    let pin_nets =
        networks(&pin_chord, &unit_rules(200), MeshSize::UNIT, 3.0, None).expect("pin on chord");
    let pin_cur = solve_section_currents_ma(&pin_nets[0], 1, 1.0);
    let west_of_pin: Vec<f64> = pin_cur
        .iter()
        .filter_map(|(s, c)| match *s {
            Span::Axis {
                axis: Axis::X, at, ..
            } if at > 100.0 && at < 450.0 => Some(c.abs()),
            _ => None,
        })
        .collect();
    assert!(
        !west_of_pin.is_empty() && west_of_pin.iter().all(|&c| (c - 1.0).abs() < 1e-6),
        "flanking sections west of pin-merged chord must measure 1.0 mA: {west_of_pin:?}"
    );
}

/// Staggered corner-to-corner `via1`/`via2` landing on `m2`: zero shorting
/// between the two vias and finite positive sheet resistance across `m2`.
#[test]
fn staggered_vias_corner_to_corner_zero_shorting() {
    let tech = gf180_tech();
    let cell = Cell {
        shapes: vec![
            shape("m1", rect(-500, 0, 260, 260), "a"),
            shape("via1", rect(0, 0, 260, 260), "a"),
            shape("m2", rect(0, 0, 520, 520), "a"),
            shape("via2", rect(260, 260, 520, 520), "a"),
            shape("m3", rect(260, 260, 1020, 520), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m3".into(),
            rect: rect(760, 260, 1020, 520),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(-500, 0, -240, 260),
        }],
    };
    let rules = rules_of(&tech, &cell);
    let nets = networks(&cell, &rules, MeshSize::UNIT, 3.0, None).expect("staggered vias");
    let net = &nets[0];
    assert_eq!(net.cuts.len(), 2);
    // Cut 0 is via1 (above -> m2), Cut 1 is via2 (below -> m2): their m2 nodes
    // must remain strictly distinct (zero corner short-circuiting).
    let via1_m2 = net.b[0];
    let via2_m2 = net.a[1];
    assert_ne!(
        via1_m2, via2_m2,
        "corner-touching via1 and via2 must not short on m2"
    );
    let m2_cur: Vec<f64> = net
        .sections
        .iter()
        .zip(solve_section_currents_ma(net, 1, 1.0))
        .filter_map(|(s, (_, c))| (s.layer == "m2").then_some(c.abs()))
        .collect();
    assert!(
        m2_cur.iter().any(|&c| c > 0.2),
        "m2 sections between staggered via1 and via2 must carry current: {m2_cur:?}"
    );
}

/// Voltage-divider `vin` `m1` pin over head contacts, multi-pin bisection down
/// to `H < 0.5 nm` and dynamic `i128` rescaling, synchronous pin-`Face`
/// isolation (order and transposition invariant), cut-covered `Face` omission,
/// translated `2^52 nm` half-integer pin and `Face` overlap weights, and
/// no-size-refinement aspect and symmetric 4-way splits.
#[test]
fn pin_separation_face_isolation_translation_and_no_size_refinement() {
    // 1. Voltage divider `vin` m1 pin directly over head contacts.
    let tech = gf180_tech();
    let mut vd_shapes = vec![
        shape("poly", rect(0, 0, 600, 600), "a"),
        shape("m1", rect(0, 0, 600, 600), "a"),
    ];
    for ix in 0..2 {
        for iy in 0..2 {
            let x0 = 70 + ix * 240;
            let y0 = 70 + iy * 240;
            vd_shapes.push(shape("contact", rect(x0, y0, x0 + 220, y0 + 220), "a"));
        }
    }
    let vd_cell = Cell {
        shapes: vd_shapes,
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(150, 150, 450, 450),
        }],
        faces: Vec::new(),
    };
    let vd_nets = networks(
        &vd_cell,
        &rules_of(&tech, &vd_cell),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("pin over head contacts");
    assert_eq!(vd_nets.len(), 1);
    assert_eq!(vd_nets[0].pins.len(), 1);

    // 2. Multi-pin bisection fixtures:
    // (a) [0,10]^2, h_fine = 4, pins at (2.5, 2.5) and (4.5, 4.5)
    // (b) [0,4]^2, h_fine = 4, pins at (1, 1) and (1.5, 1.5) -> 4 extra splits to H = 0.25 nm
    // (c) [0,5]^2, h_fine = 5, pins at (0.5, 0.5) and (1, 1) -> 0.625 nm exact at scale >= 32
    let pin_cases = [
        (rect(0, 0, 10, 10), 4, rect(2, 2, 3, 3), rect(4, 4, 5, 5)),
        (rect(0, 0, 4, 4), 4, rect(0, 0, 2, 2), rect(1, 1, 2, 2)),
        (rect(0, 0, 5, 5), 5, rect(0, 0, 1, 1), rect(0, 0, 2, 2)),
    ];
    for (box_r, h_fine, p0, p1) in pin_cases {
        let c = Cell {
            shapes: vec![shape("m1", box_r, "a")],
            pins: vec![
                Pin {
                    net: "a".into(),
                    layer: "m1".into(),
                    rect: p0,
                },
                Pin {
                    net: "a".into(),
                    layer: "m1".into(),
                    rect: p1,
                },
            ],
            faces: Vec::new(),
        };
        let built =
            networks(&c, &unit_rules(h_fine), MeshSize::UNIT, 3.0, None).expect("pin separation");
        let mid0 = built[0].pins[0][0].nodes[0];
        let mid1 = built[0].pins[1][0].nodes[0];
        assert_ne!(
            mid0, mid1,
            "distinct pin exits on {box_r} at h_fine={h_fine} must not share a node"
        );
    }

    // 3. [0,560] x [0,280], h_fine = 280, pin (280, 140) with abutting left/right
    // Faces: unshorted sections at x = 140 and x = 420 read the injected currents.
    let abut_cell = Cell {
        shapes: vec![shape("m1", rect(0, 0, 560, 280), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(278, 138, 282, 142),
        }],
        faces: vec![
            Face {
                key: 1,
                plate: 0,
                layer: "m1".into(),
                rect: rect(0, 0, 280, 280),
            },
            Face {
                key: 2,
                plate: 0,
                layer: "m1".into(),
                rect: rect(280, 0, 560, 280),
            },
        ],
    };
    let abut_nets =
        networks(&abut_cell, &unit_rules(280), MeshSize::UNIT, 3.0, None).expect("abutting");
    let c1 = solve_section_currents_ma(&abut_nets[0], 1, 1.0);
    let c2 = solve_section_currents_ma(&abut_nets[0], 2, 1.0);
    assert!(
        c1.iter()
            .any(|(s, cur)| matches!(*s, Span::Axis { axis: Axis::X, at, .. } if (at - 140.0).abs() < 1e-9) && cur.abs() > 0.25),
        "expected unshorted readout at x = 140: {c1:?}"
    );
    assert!(
        c2.iter()
            .any(|(s, cur)| matches!(*s, Span::Axis { axis: Axis::X, at, .. } if (at - 420.0).abs() < 1e-9) && cur.abs() > 0.25),
        "expected unshorted readout at x = 420: {c2:?}"
    );

    // 4. [0,280]^2, h_fine = 280, pin (140, 140) with left/right Faces [0,140]
    // and [140,280]: refines to H = 70 and reads half the injected current at
    // x = 70 and x = 210.
    let sq_cell = Cell {
        shapes: vec![shape("m1", rect(0, 0, 280, 280), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(138, 138, 142, 142),
        }],
        faces: vec![
            Face {
                key: 1,
                plate: 0,
                layer: "m1".into(),
                rect: rect(0, 0, 140, 280),
            },
            Face {
                key: 2,
                plate: 0,
                layer: "m1".into(),
                rect: rect(140, 0, 280, 280),
            },
        ],
    };
    let sq_nets =
        networks(&sq_cell, &unit_rules(280), MeshSize::UNIT, 3.0, None).expect("sq faces");
    let sq_c1 = solve_section_currents_ma(&sq_nets[0], 1, 1.0);
    let sq_c2 = solve_section_currents_ma(&sq_nets[0], 2, 1.0);
    let at_70 = sq_c1
        .iter()
        .find(
            |(s, _)| matches!(*s, Span::Axis { axis: Axis::X, at, .. } if (at - 70.0).abs() < 1e-9),
        )
        .map(|(_, cur)| cur.abs());
    let at_210 = sq_c2
        .iter()
        .find(|(s, _)| matches!(*s, Span::Axis { axis: Axis::X, at, .. } if (at - 210.0).abs() < 1e-9))
        .map(|(_, cur)| cur.abs());
    assert!(
        matches!(at_70, Some(v) if (v - 0.5).abs() < 1e-6),
        "expected 0.5 mA at x = 70, got {at_70:?}"
    );
    assert!(
        matches!(at_210, Some(v) if (v - 0.5).abs() < 1e-6),
        "expected 0.5 mA at x = 210, got {at_210:?}"
    );

    // 5. [0,280]^2, h_fine = 140, pin (140, 140) with bottom and left Faces:
    // invariant to reversing Face input order and transposing (x, y).
    let make_sync = |faces: Vec<Face>| Cell {
        shapes: vec![shape("m1", rect(0, 0, 280, 280), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(138, 138, 142, 142),
        }],
        faces,
    };
    let f_bot = Face {
        key: 1,
        plate: 0,
        layer: "m1".into(),
        rect: rect(0, 0, 280, 140),
    };
    let f_left = Face {
        key: 2,
        plate: 0,
        layer: "m1".into(),
        rect: rect(0, 0, 140, 280),
    };
    let net_ab = networks(
        &make_sync(vec![f_bot.clone(), f_left.clone()]),
        &unit_rules(140),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("order ab");
    let net_ba = networks(
        &make_sync(vec![f_left, f_bot]),
        &unit_rules(140),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("order ba");
    assert_eq!(net_ab[0].nodes, net_ba[0].nodes);
    assert_eq!(net_ab[0].a, net_ba[0].a);
    assert_eq!(net_ab[0].b, net_ba[0].b);
    assert_eq!(net_ab[0].sections, net_ba[0].sections);

    // 6. Face physically covered by an equipotential cut containing p: geometric
    // separation completes cleanly while final-root validation omits zero-face
    // shorted crossings inside the cut.
    let cut_face_cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 280, 280), "a"),
            shape("via1", rect(0, 0, 280, 280), "a"),
            shape("m2", rect(0, 0, 280, 280), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(138, 138, 142, 142),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 280, 280),
        }],
    };
    let cut_face_nets = networks(&cut_face_cell, &unit_rules(280), MeshSize::UNIT, 3.0, None)
        .expect("cut-covered face builds cleanly");
    assert!(
        cut_face_nets[0].sections.iter().all(|s| s.layer != "m1"),
        "fully shorted m1 under cut emits zero sections"
    );

    // 7. Translated half-integer pin lookup ([1, 2]^2 + 2^52) and translated
    // Face overlap weights (four 1.5 nm cells + 2^52) match unshifted exactly.
    let shift: i64 = 1i64 << 52;
    let unshifted_pin = Cell {
        shapes: vec![shape("m1", rect(1, 1, 2, 2), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(1, 1, 2, 2),
        }],
        faces: Vec::new(),
    };
    let shifted_pin = Cell {
        shapes: vec![shape(
            "m1",
            rect(shift + 1, shift + 1, shift + 2, shift + 2),
            "a",
        )],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(shift + 1, shift + 1, shift + 2, shift + 2),
        }],
        faces: Vec::new(),
    };
    let n0 =
        networks(&unshifted_pin, &unit_rules(2), MeshSize::UNIT, 3.0, None).expect("unshifted pin");
    let n1 =
        networks(&shifted_pin, &unit_rules(2), MeshSize::UNIT, 3.0, None).expect("shifted pin");
    assert_eq!(n0[0].nodes, n1[0].nodes);
    assert_eq!(n0[0].pins[0][0].nodes, n1[0].pins[0][0].nodes);

    let unshifted_face = Cell {
        shapes: vec![shape("m1", rect(0, 0, 6, 2), "a")],
        pins: Vec::new(),
        faces: vec![Face {
            key: 9,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 6, 2),
        }],
    };
    let shifted_face = Cell {
        shapes: vec![shape("m1", rect(shift, 0, shift + 6, 2), "a")],
        pins: Vec::new(),
        faces: vec![Face {
            key: 9,
            plate: 0,
            layer: "m1".into(),
            rect: rect(shift, 0, shift + 6, 2),
        }],
    };
    let nf0 = networks(
        &unshifted_face,
        &unit_rules(6),
        MeshSize::inv_pow2(2),
        3.0,
        None,
    )
    .expect("unshifted face");
    let nf1 = networks(
        &shifted_face,
        &unit_rules(6),
        MeshSize::inv_pow2(2),
        3.0,
        None,
    )
    .expect("shifted face");
    assert_eq!(nf0[0].contacts, nf1[0].contacts);

    // 8. No-size-refinement path:
    // (a) 100 x 1 at aspect = 3, MeshSize::Unbounded -> 34 cells
    let m = meshed(
        &[rect(0, 0, 100, 1)],
        MeshSize::Unbounded,
        3.0,
        &[],
        MOST_CELLS,
    )
    .expect("100x1");
    assert_eq!(m.cells.len(), 34, "Unbounded must emit 34 cells");
    // (b) U = F = [0, 2]^2 with centered pin (1, 1), size = Unbounded, aspect = 3 ->
    // 16 equal 0.5 x 0.5 squares invariant under transposition.
    let sym_inf = Cell {
        shapes: vec![shape("m1", rect(0, 0, 2, 2), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(0, 0, 2, 2),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 2, 2),
        }],
    };
    let sym_nets =
        networks(&sym_inf, &unit_rules(2), MeshSize::Unbounded, 3.0, None).expect("sym inf");
    // 16 equal 0.5 x 0.5 squares (24 interior FVM faces) with the 4 center
    // squares meeting at (1, 1) merged by the pin exit -> 13 electrical nodes.
    assert_eq!(
        sym_nets[0].nodes, 13,
        "expected 16 squares with 4 pin-merged at center"
    );
    assert_eq!(sym_nets[0].face_factor.len(), 24);
    assert!(
        sym_nets[0]
            .face_factor
            .iter()
            .all(|&f| (f - 1.0).abs() < 1e-12),
        "all 16 equal squares must have unit conductance factor"
    );
}

/// A `10 um x 10 um` plate with a `10 nm` step produces `O(10^2)` cells rather
/// than `O(10^4)` cells, and every pair of face-adjacent leaves inside `U`
/// satisfies the 2:1 balance invariant (`H_a / H_b in {1/2, 1, 2}`).
#[test]
fn ten_nm_sliver_stress_and_two_to_one_leaf_balance() {
    let rects = [
        rect(0, 0, 10_000, 10_000),
        rect(10_000, 4_000, 10_010, 6_000),
    ];
    let m = meshed(&rects, MeshSize::int(230), 3.0, &[], MOST_CELLS).expect("sliver plate");
    assert!(
        m.cells.len() < 500,
        "10 nm sliver on 10 um plate should produce O(10^2) cells, got {}",
        m.cells.len()
    );

    // Explicitly verify 2:1 balance across all face-adjacent leaves on a
    // multi-feature piece with concave corners, cuts, and pins.
    let complex = [
        rect(0, 0, 12_000, 12_000),
        rect(12_000, 5_000, 14_000, 5_500),
        rect(-2_000, 2_000, 0, 2_400),
    ];
    let cuts = [rect(500, 500, 760, 760)];
    let pins = [(2 * 13_000i128, 2 * 5_250i128)];
    let mut diag_budget = DiagonalBudget::default();
    let union = build_piece_union(&complex, &mut diag_budget).expect("union");
    let features = build_piece_features(
        &union,
        &cuts,
        &[],
        &pins,
        dyadic_int(230),
        QUADTREE_COARSE_LOG2,
        complex.len(),
    )
    .expect("features");
    let qt = build_quadtree(
        &union,
        &features,
        dyadic_int(230),
        3.0,
        MOST_CELLS,
        QUADTREE_COARSE_LOG2,
        None,
    )
    .expect("quadtree");

    let scale = (1u128 << qt.space.scale_shift) as f64;
    let boxes_f64: Vec<[f64; 4]> = qt
        .leaves
        .iter()
        .map(|e| {
            [
                e[0] as f64 / scale,
                e[1] as f64 / scale,
                e[2] as f64 / scale,
                e[3] as f64 / scale,
            ]
        })
        .collect();

    for i in 0..boxes_f64.len() {
        let a = boxes_f64[i];
        let ha = a[2] - a[0];
        for b in &boxes_f64[i + 1..] {
            let hb = b[2] - b[0];
            let touch_x = ((a[2] - b[0]).abs() < 1e-6 || (b[2] - a[0]).abs() < 1e-6)
                && a[1].max(b[1]) + 1e-6 < a[3].min(b[3]);
            let touch_y = ((a[3] - b[1]).abs() < 1e-6 || (b[3] - a[1]).abs() < 1e-6)
                && a[0].max(b[0]) + 1e-6 < a[2].min(b[2]);
            if touch_x || touch_y {
                let ratio = ha.max(hb) / ha.min(hb);
                assert!(
                    ratio <= 2.0 + 1e-6,
                    "2:1 leaf balance violated: {a:?} (H={ha}) vs {b:?} (H={hb}), ratio={ratio}"
                );
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Transform {
    Rot90,
    FlipX,
    FlipY,
}

fn transform_pt(t: Transform, x: i64, y: i64) -> (i64, i64) {
    match t {
        Transform::Rot90 => (-y, x),
        Transform::FlipX => (-x, y),
        Transform::FlipY => (x, -y),
    }
}

fn transform_rect(t: Transform, r: Rect) -> Rect {
    let (x0, y0) = transform_pt(t, r.x0, r.y0);
    let (x1, y1) = transform_pt(t, r.x1, r.y1);
    Rect {
        x0: x0.min(x1),
        y0: y0.min(y1),
        x1: x0.max(x1),
        y1: y0.max(y1),
    }
}

fn transform_cell(t: Transform, c: &Cell) -> Cell {
    Cell {
        shapes: c
            .shapes
            .iter()
            .map(|s| Shape {
                layer: s.layer.clone(),
                rect: transform_rect(t, s.rect),
                net: s.net.clone(),
            })
            .collect(),
        pins: c
            .pins
            .iter()
            .map(|p| Pin {
                net: p.net.clone(),
                layer: p.layer.clone(),
                rect: transform_rect(t, p.rect),
            })
            .collect(),
        faces: c
            .faces
            .iter()
            .map(|f| Face {
                key: f.key,
                plate: f.plate,
                layer: f.layer.clone(),
                rect: transform_rect(t, f.rect),
            })
            .collect(),
    }
}

fn transform_span(t: Transform, s: Span) -> Span {
    match s {
        Span::Axis {
            axis,
            at,
            low,
            high,
        } => match (t, axis) {
            (Transform::Rot90, Axis::X) => Span::Axis {
                axis: Axis::Y,
                at,
                low: -high,
                high: -low,
            },
            (Transform::Rot90, Axis::Y) => Span::Axis {
                axis: Axis::X,
                at: -at,
                low,
                high,
            },
            (Transform::FlipX, Axis::X) => Span::Axis {
                axis: Axis::X,
                at: -at,
                low,
                high,
            },
            (Transform::FlipX, Axis::Y) => Span::Axis {
                axis: Axis::Y,
                at,
                low: -high,
                high: -low,
            },
            (Transform::FlipY, Axis::X) => Span::Axis {
                axis: Axis::X,
                at,
                low: -high,
                high: -low,
            },
            (Transform::FlipY, Axis::Y) => Span::Axis {
                axis: Axis::Y,
                at: -at,
                low,
                high,
            },
        },
        Span::Diagonal { x0, y0, x1, y1 } => {
            let (ax, ay) = transform_pt(t, x0, y0);
            let (bx, by) = transform_pt(t, x1, y1);
            if (ax, ay) <= (bx, by) {
                Span::Diagonal {
                    x0: ax,
                    y0: ay,
                    x1: bx,
                    y1: by,
                }
            } else {
                Span::Diagonal {
                    x0: bx,
                    y0: by,
                    x1: ax,
                    y1: ay,
                }
            }
        }
    }
}

fn span_key(layer: &str, s: Span) -> (String, u8, i64, i64, i64, i64) {
    match s {
        Span::Axis {
            axis,
            at,
            low,
            high,
        } => (
            layer.to_string(),
            if axis == Axis::X { 0 } else { 1 },
            (at * 1024.0).round() as i64,
            low,
            high,
            0,
        ),
        Span::Diagonal { x0, y0, x1, y1 } => (layer.to_string(), 2, x0, y0, x1, y1),
    }
}

/// 90-degree rotation and X/Y reflection invariance: raw readouts match within
/// `<= 1e-12` relative for DC, `average`, `each direction`, `rms`, and
/// stable-peak `bidirectional` (with branch-formula validation when peaks tie),
/// and ordered replay reproduces both `LayerCurrent.worst` and `.over`.
#[test]
fn rotation_and_reflection_raw_readout_and_ordered_replay_invariance() {
    let tech = gf180_tech();
    let base = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 3_000, 800), "a"),
            shape("m1", rect(2_700, 500, 3_600, 3_200), "a"),
            shape("via1", rect(2_900, 2_500, 3_400, 3_000), "a"),
            shape("m2", rect(2_800, 2_400, 5_600, 3_200), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m2".into(),
            rect: rect(4_800, 2_400, 5_600, 3_200),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 600, 800),
        }],
    };
    let rules = rules_of(&tech, &base);

    let dc = Entering {
        state: "dc".into(),
        condition: String::new(),
        times: None,
        amperes: vec![(1, vec![0.4e-3])],
        gross: HashMap::from([(1, vec![0.4e-3])]),
        left_out: HashMap::new(),
    };
    let sw_times = vec![0.0, 1e-9, 2e-9, 3e-9];
    // High-current switching waveform (asymmetric peak ordering) so both wire
    // and cut layers emit non-empty `over` lists alongside `worst`.
    let sw_wave = vec![3.6e-3, -1.2e-3, 3.0e-3, 3.6e-3];
    let sw = Entering {
        state: "sw".into(),
        condition: String::new(),
        times: Some(sw_times.clone()),
        amperes: vec![(1, sw_wave.clone())],
        gross: HashMap::from([(1, sw_wave.iter().map(|v| v.abs()).collect())]),
        left_out: HashMap::new(),
    };
    let sw_period = Period {
        w: Matrix {
            values: &sw_wave,
            rows: 1,
            columns: sw_wave.len(),
        },
        times: &sw_times,
    };
    let switching_figs = |unit_currents: &[f64]| -> Vec<[f64; 4]> {
        let flat = over_periods(
            Matrix {
                values: unit_currents,
                rows: unit_currents.len(),
                columns: 1,
            },
            &[sw_period],
        );
        flat[0]
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect()
    };
    let transform_pt_f64 = |t: Transform, x: f64, y: f64| -> (f64, f64) {
        match t {
            Transform::Rot90 => (-y, x),
            Transform::FlipX => (-x, y),
            Transform::FlipY => (x, -y),
        }
    };
    let cut_key = |layer: &str, x_nm: f64, y_nm: f64| -> (String, i64, i64) {
        (
            layer.to_string(),
            (x_nm * 1024.0).round() as i64,
            (y_nm * 1024.0).round() as i64,
        )
    };
    #[derive(Clone, Debug)]
    struct ReplayedWire {
        x_um: f64,
        y_um: f64,
        width_um: f64,
        cuts: i32,
        below: String,
        state: String,
        figure: String,
        resistances: String,
        exit: String,
        value_ma: f64,
        limit_ma: f64,
        ratio: f64,
        judged_value_ma: f64,
        judged_limit_ma: f64,
        judged_ratio: f64,
    }
    #[derive(Clone, Debug)]
    struct ReplayedLayer {
        layer: String,
        worst: ReplayedWire,
        over: Vec<ReplayedWire>,
    }
    let replay_ordered_report = |net: &Network, cell: &Cell| -> Vec<ReplayedLayer> {
        let mut by_meta: Vec<(&'static str, &'static str, String, &'static str)> = Vec::new();
        let mut sec_store = crate::measuring::Store::of(net.sections.len()).expect("sec store");
        let mut cut_store = crate::measuring::Store::of(net.cuts.len()).expect("cut store");
        let layer_limits = |layer: &str, below: &str| -> [f64; 4] {
            if tech.unlimited().iter().any(|l| l == layer) {
                return [0.0, f64::NAN, 0.0, f64::NAN];
            }
            let b = if tech.is_cut(layer) { below } else { "" };
            let steady = tech.current_limit(layer, 125.0, b).expect("steady");
            let rev = if tech
                .gives(layer, 125.0, tech::Reversing::Bidirectional, b)
                .expect("gives rev")
            {
                tech.reversing_limit(layer, 125.0, tech::Reversing::Bidirectional, b)
                    .expect("rev")
            } else {
                f64::NAN
            };
            let rms = if tech
                .gives(layer, 125.0, tech::Reversing::Rms, b)
                .expect("gives rms")
            {
                tech.reversing_limit(layer, 125.0, tech::Reversing::Rms, b)
                    .expect("rms")
            } else {
                f64::NAN
            };
            let each = if rev.is_nan() { steady } else { f64::NAN };
            [steady, rev, each, rms]
        };
        let mut sec_limits_dc = Vec::with_capacity(net.sections.len());
        let mut sec_limits_sw = Vec::with_capacity(net.sections.len() * 4);
        for s in &net.sections {
            let lim = layer_limits(&s.layer, "");
            sec_limits_dc.push(lim[0]);
            sec_limits_sw.extend(lim);
        }
        let mut cut_limits_dc = Vec::with_capacity(net.cuts.len());
        let mut cut_limits_sw = Vec::with_capacity(net.cuts.len() * 4);
        for c in &net.cuts {
            let lim = layer_limits(&c.layer, &c.below);
            cut_limits_dc.push(lim[0]);
            cut_limits_sw.extend(lim);
        }
        let fig_names = ["average", "bidirectional", "each direction", "rms"];
        let resistances_order = [
            (tech::Resistances::Typical, "typical"),
            (tech::Resistances::High, "high"),
            (tech::Resistances::Low, "low"),
        ];
        for (res_kind, res_name) in resistances_order {
            let g = crate::measuring::conductances(net, &tech, res_kind, None)
                .expect("tech conductances");
            for exit in &net.pins[0] {
                let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
                let (sec_unit, cut_unit) = solve_with_conductances(net, 1, 1.0, &grounded, &g);
                // 1. DC state ("dc", figure "average").
                let dc_first = by_meta.len() as i64;
                by_meta.push(("dc", res_name, exit.name.clone(), "average"));
                let sec_dc_vals: Vec<f64> = net
                    .sections
                    .iter()
                    .zip(&sec_unit)
                    .map(|(s, (_, u))| (u * 0.4).abs() / (s.span.length() / 1000.0))
                    .collect();
                let cut_dc_vals: Vec<f64> = net
                    .cuts
                    .iter()
                    .zip(&cut_unit)
                    .map(|(c, (_, _, _, u))| (u * 0.4).abs() / (c.shapes.len() as f64))
                    .collect();
                if !net.sections.is_empty() {
                    crate::worst::record(
                        crate::worst::Kept {
                            key: &mut sec_store.key,
                            value: &mut sec_store.value,
                            limit: &mut sec_store.limit,
                            by: &mut sec_store.by,
                        },
                        &mut sec_store.names,
                        Matrix {
                            values: &sec_dc_vals,
                            rows: net.sections.len(),
                            columns: 1,
                        },
                        Matrix {
                            values: &sec_limits_dc,
                            rows: net.sections.len(),
                            columns: 1,
                        },
                        dc_first,
                    )
                    .expect("replay sec dc");
                }
                if !net.cuts.is_empty() {
                    crate::worst::record(
                        crate::worst::Kept {
                            key: &mut cut_store.key,
                            value: &mut cut_store.value,
                            limit: &mut cut_store.limit,
                            by: &mut cut_store.by,
                        },
                        &mut cut_store.names,
                        Matrix {
                            values: &cut_dc_vals,
                            rows: net.cuts.len(),
                            columns: 1,
                        },
                        Matrix {
                            values: &cut_limits_dc,
                            rows: net.cuts.len(),
                            columns: 1,
                        },
                        dc_first,
                    )
                    .expect("replay cut dc");
                }
                // 2. Switching state ("sw", 4 figures).
                let sw_first = by_meta.len() as i64;
                for &f_name in &fig_names {
                    by_meta.push(("sw", res_name, exit.name.clone(), f_name));
                }
                let sec_sw_raw =
                    switching_figs(&sec_unit.iter().map(|(_, u)| *u).collect::<Vec<_>>());
                let mut sec_sw_vals = Vec::with_capacity(net.sections.len() * 4);
                for (s, figs) in net.sections.iter().zip(&sec_sw_raw) {
                    let w_um = s.span.length() / 1000.0;
                    for &f in figs {
                        sec_sw_vals.push((f * 1e3) / w_um);
                    }
                }
                let cut_sw_raw =
                    switching_figs(&cut_unit.iter().map(|(_, _, _, u)| *u).collect::<Vec<_>>());
                let mut cut_sw_vals = Vec::with_capacity(net.cuts.len() * 4);
                for (c, figs) in net.cuts.iter().zip(&cut_sw_raw) {
                    for &f in figs {
                        cut_sw_vals.push((f * 1e3) / (c.shapes.len() as f64));
                    }
                }
                if !net.sections.is_empty() {
                    crate::worst::record(
                        crate::worst::Kept {
                            key: &mut sec_store.key,
                            value: &mut sec_store.value,
                            limit: &mut sec_store.limit,
                            by: &mut sec_store.by,
                        },
                        &mut sec_store.names,
                        Matrix {
                            values: &sec_sw_vals,
                            rows: net.sections.len(),
                            columns: 4,
                        },
                        Matrix {
                            values: &sec_limits_sw,
                            rows: net.sections.len(),
                            columns: 4,
                        },
                        sw_first,
                    )
                    .expect("replay sec sw");
                }
                if !net.cuts.is_empty() {
                    crate::worst::record(
                        crate::worst::Kept {
                            key: &mut cut_store.key,
                            value: &mut cut_store.value,
                            limit: &mut cut_store.limit,
                            by: &mut cut_store.by,
                        },
                        &mut cut_store.names,
                        Matrix {
                            values: &cut_sw_vals,
                            rows: net.cuts.len(),
                            columns: 4,
                        },
                        Matrix {
                            values: &cut_limits_sw,
                            rows: net.cuts.len(),
                            columns: 4,
                        },
                        sw_first,
                    )
                    .expect("replay cut sw");
                }
            }
        }
        let ratio_of = |v: f64, lim: f64| if lim > 0.0 { v / lim } else { 0.0 };
        let first_worst_of = |ks: &[usize], key: &[f64], lim: &[f64]| -> usize {
            let mut largest = ks[0];
            for &k in &ks[1..] {
                if key[k] > key[largest] {
                    largest = k;
                }
            }
            let exceeds = lim[largest] > 0.0 && key[largest] > 1.0;
            ks.iter()
                .copied()
                .filter(|&k| {
                    key[k] * (1.0 + ROUNDING) >= key[largest]
                        && (!exceeds || (lim[k] > 0.0 && key[k] > 1.0))
                })
                .min()
                .unwrap_or(largest)
        };
        let first_named_of =
            |ks: &[usize], judged: usize, key: &[f64], val: &[f64], lim: &[f64], zero: f64| {
                let over = lim[judged] > 0.0 && key[judged] > 1.0;
                ks.iter()
                    .copied()
                    .filter(|&k| {
                        ((lim[k] > 0.0 && key[k] > 1.0) == over)
                            && (crate::measuring::tied(key[k], key[judged], 0.0)
                                || (val[k].abs() <= zero && val[judged].abs() <= zero))
                    })
                    .min()
                    .unwrap_or(judged)
            };
        let naming_of = |store: &crate::measuring::Store, k: usize, zero: f64| -> (f64, f64, i64) {
            let over = store.limit[k] > 0.0 && store.key[k] > 1.0;
            if let Some(n) = store.names.named(k, zero, over)
                && n.key.is_finite()
                && store.key[k].is_finite()
            {
                (n.value, n.limit, n.by)
            } else {
                (store.value[k], store.limit[k], store.by[k])
            }
        };
        let make_sec = |k: usize, judged: usize, zero: f64| -> ReplayedWire {
            let (val, lim, by) = naming_of(&sec_store, k, zero);
            let (state, res, ref exit, fig) = by_meta[by as usize];
            let sec = &net.sections[k];
            let (x, y) = sec.middle();
            let jv = sec_store.value[judged];
            let jl = sec_store.limit[judged];
            ReplayedWire {
                x_um: x / 1000.0,
                y_um: y / 1000.0,
                width_um: sec.length() / 1000.0,
                cuts: 0,
                below: String::new(),
                state: state.to_string(),
                figure: fig.to_string(),
                resistances: res.to_string(),
                exit: exit.clone(),
                value_ma: val,
                limit_ma: lim,
                ratio: ratio_of(val, lim),
                judged_value_ma: jv,
                judged_limit_ma: jl,
                judged_ratio: ratio_of(jv, jl),
            }
        };
        let make_cut = |k: usize, judged: usize, zero: f64| -> ReplayedWire {
            let (val, lim, by) = naming_of(&cut_store, k, zero);
            let (state, res, ref exit, fig) = by_meta[by as usize];
            let cut = &net.cuts[k];
            let jv = cut_store.value[judged];
            let jl = cut_store.limit[judged];
            ReplayedWire {
                x_um: cut.x_nm / 1000.0,
                y_um: cut.y_nm / 1000.0,
                width_um: 0.0,
                cuts: cut.shapes.len() as i32,
                below: cut.below.clone(),
                state: state.to_string(),
                figure: fig.to_string(),
                resistances: res.to_string(),
                exit: exit.clone(),
                value_ma: val,
                limit_ma: lim,
                ratio: ratio_of(val, lim),
                judged_value_ma: jv,
                judged_limit_ma: jl,
                judged_ratio: ratio_of(jv, jl),
            }
        };
        let drawn = crate::measuring::Drawn::of(net, cell, &[]);
        let mut out = Vec::new();
        let mut sec_by_layer: Vec<(String, Vec<usize>)> = Vec::new();
        let mut sec_layer_idx: HashMap<&str, usize> = HashMap::new();
        for (k, s) in net.sections.iter().enumerate() {
            if sec_store.key[k] >= 0.0 {
                let i = *sec_layer_idx.entry(s.layer.as_str()).or_insert_with(|| {
                    sec_by_layer.push((s.layer.clone(), Vec::new()));
                    sec_by_layer.len() - 1
                });
                sec_by_layer[i].1.push(k);
            }
        }
        let sec_zero = sec_store.names.zero();
        for (layer, ks) in sec_by_layer {
            let k = first_worst_of(&ks, &sec_store.key, &sec_store.limit);
            let named = first_named_of(
                &ks,
                k,
                &sec_store.key,
                &sec_store.value,
                &sec_store.limit,
                sec_zero,
            );
            let worst = make_sec(named, k, sec_zero);
            let over_ks: Vec<usize> = ks
                .iter()
                .copied()
                .filter(|&k| sec_store.limit[k] > 0.0 && sec_store.key[k] > 1.0)
                .collect();
            let mut worsts: Vec<(usize, usize)> = Vec::new();
            let mut place: HashMap<usize, usize> = HashMap::new();
            for wire in crate::measuring::wires(net, &over_ks, &drawn).expect("replay wires") {
                let judged = first_worst_of(&wire, &sec_store.key, &sec_store.limit);
                let w_named = first_named_of(
                    &wire,
                    judged,
                    &sec_store.key,
                    &sec_store.value,
                    &sec_store.limit,
                    sec_zero,
                );
                match place.get(&w_named) {
                    Some(&at) => worsts[at].1 = judged,
                    None => {
                        place.insert(w_named, worsts.len());
                        worsts.push((w_named, judged));
                    }
                }
            }
            let mut keyed = vec![f64::NEG_INFINITY; sec_store.key.len()];
            for &(n, j) in &worsts {
                keyed[n] = sec_store.key[j];
            }
            let ref_tied = |a: f64, b: f64, zero: f64| -> bool {
                if !(a.is_finite() && b.is_finite()) {
                    a == b
                } else {
                    (a - b).abs() <= TIES * a.abs().max(b.abs())
                        || (a.abs() <= zero && b.abs() <= zero)
                }
            };
            let independent_ordered = |ks: &[usize], value: &[f64], zero: f64| -> Vec<usize> {
                let mut rem: Vec<usize> = ks.to_vec();
                rem.sort_unstable();
                let mut sorted = Vec::with_capacity(rem.len());
                while !rem.is_empty() {
                    let max_v = rem
                        .iter()
                        .map(|&k| value[k])
                        .fold(f64::NEG_INFINITY, f64::max);
                    let pos = rem
                        .iter()
                        .position(|&k| ref_tied(value[k], max_v, zero))
                        .expect("maximum element is tied with itself");
                    sorted.push(rem.remove(pos));
                }
                sorted
            };
            let places: Vec<usize> = worsts.iter().map(|&(n, _)| n).collect();
            let over: Vec<ReplayedWire> = independent_ordered(&places, &keyed, 0.0)
                .into_iter()
                .map(|n| make_sec(n, worsts[place[&n]].1, sec_zero))
                .collect();
            out.push(ReplayedLayer { layer, worst, over });
        }
        let mut cut_by_layer: Vec<(String, Vec<usize>)> = Vec::new();
        let mut cut_layer_idx: HashMap<&str, usize> = HashMap::new();
        for (k, c) in net.cuts.iter().enumerate() {
            if cut_store.key[k] >= 0.0 {
                let i = *cut_layer_idx.entry(c.layer.as_str()).or_insert_with(|| {
                    cut_by_layer.push((c.layer.clone(), Vec::new()));
                    cut_by_layer.len() - 1
                });
                cut_by_layer[i].1.push(k);
            }
        }
        let cut_zero = cut_store.names.zero();
        for (layer, ks) in cut_by_layer {
            let k = first_worst_of(&ks, &cut_store.key, &cut_store.limit);
            let named = first_named_of(
                &ks,
                k,
                &cut_store.key,
                &cut_store.value,
                &cut_store.limit,
                cut_zero,
            );
            let worst = make_cut(named, k, cut_zero);
            let over_ks: Vec<usize> = ks
                .iter()
                .copied()
                .filter(|&k| cut_store.limit[k] > 0.0 && cut_store.key[k] > 1.0)
                .collect();
            let ref_tied_cut = |a: f64, b: f64, zero: f64| -> bool {
                if !(a.is_finite() && b.is_finite()) {
                    a == b
                } else {
                    (a - b).abs() <= TIES * a.abs().max(b.abs())
                        || (a.abs() <= zero && b.abs() <= zero)
                }
            };
            let independent_ordered_cuts = |ks: &[usize], value: &[f64], zero: f64| -> Vec<usize> {
                let mut rem: Vec<usize> = ks.to_vec();
                rem.sort_unstable();
                let mut sorted = Vec::with_capacity(rem.len());
                while !rem.is_empty() {
                    let max_v = rem
                        .iter()
                        .map(|&k| value[k])
                        .fold(f64::NEG_INFINITY, f64::max);
                    let pos = rem
                        .iter()
                        .position(|&k| ref_tied_cut(value[k], max_v, zero))
                        .expect("maximum element is tied with itself");
                    sorted.push(rem.remove(pos));
                }
                sorted
            };
            let over: Vec<ReplayedWire> = independent_ordered_cuts(&over_ks, &cut_store.key, 0.0)
                .into_iter()
                .map(|k| make_cut(k, k, cut_zero))
                .collect();
            out.push(ReplayedLayer { layer, worst, over });
        }
        out
    };
    let assert_matches_replay = |tag: &str,
                                 layer: &str,
                                 got: &electromigration_report_rust_proto::ledare::WireCurrent,
                                 exp: &ReplayedWire| {
        assert_eq!(got.state, exp.state, "{tag} {layer} state");
        assert_eq!(got.figure, exp.figure, "{tag} {layer} figure");
        assert_eq!(
            got.resistances, exp.resistances,
            "{tag} {layer} resistances"
        );
        assert_eq!(got.exit, exp.exit, "{tag} {layer} exit");
        assert_eq!(got.cuts, exp.cuts, "{tag} {layer} cuts");
        assert_eq!(got.below, exp.below, "{tag} {layer} below");
        for (field, g, e) in [
            ("x_um", got.x_um, exp.x_um),
            ("y_um", got.y_um, exp.y_um),
            ("width_um", got.width_um, exp.width_um),
            ("value_ma", got.value_ma, exp.value_ma),
            ("limit_ma", got.limit_ma, exp.limit_ma),
            ("ratio", got.ratio, exp.ratio),
            (
                "judged_value_ma",
                got.judged_value_ma.unwrap_or(got.value_ma),
                exp.judged_value_ma,
            ),
            (
                "judged_limit_ma",
                got.judged_limit_ma.unwrap_or(got.limit_ma),
                exp.judged_limit_ma,
            ),
            (
                "judged_ratio",
                got.judged_ratio.unwrap_or(got.ratio),
                exp.judged_ratio,
            ),
        ] {
            assert!(
                (g - e).abs() <= 1e-12 * e.abs().max(1.0),
                "{tag} {layer} {field}: got {g} vs replayed {e}"
            );
        }
    };
    let assert_wc_provenance = |tag: &str,
                                layer: &str,
                                wc: &electromigration_report_rust_proto::ledare::WireCurrent,
                                net: &Network| {
        let is_cut = wc.cuts > 0;
        assert!(!wc.state.is_empty(), "{tag} {layer} missing state");
        assert!(!wc.figure.is_empty(), "{tag} {layer} missing figure");
        assert!(
            !wc.resistances.is_empty(),
            "{tag} {layer} missing resistances"
        );
        assert!(!wc.exit.is_empty(), "{tag} {layer} missing exit");
        let res_kind = match wc.resistances.as_str() {
            "typical" => tech::Resistances::Typical,
            "high" => tech::Resistances::High,
            "low" => tech::Resistances::Low,
            other => panic!("unexpected resistances {other}"),
        };
        let exit = net
            .pins
            .iter()
            .flat_map(|p| p.iter())
            .find(|e| e.name == wc.exit)
            .unwrap_or_else(|| panic!("{tag} {layer}: exit {:?} not found", wc.exit));
        let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
        let g =
            crate::measuring::conductances(net, &tech, res_kind, None).expect("tech conductances");
        let (sec_unit, cut_unit) = solve_with_conductances(net, 1, 1.0, &grounded, &g);
        let fig_idx = match wc.figure.as_str() {
            "average" => 0,
            "bidirectional" => 1,
            "each direction" => 2,
            "rms" => 3,
            other => panic!("unexpected figure {other}"),
        };
        if is_cut {
            let (_, _, _, unit_c) = cut_unit
                .iter()
                .find(|(l, x_nm, y_nm, _)| {
                    l == layer
                        && ((x_nm / 1000.0) - wc.x_um).abs() <= 1e-9
                        && ((y_nm / 1000.0) - wc.y_um).abs() <= 1e-9
                })
                .unwrap_or_else(|| panic!("{tag} {layer}: no cut at ({}, {})", wc.x_um, wc.y_um));
            let expected_ma = if wc.state == "dc" {
                (unit_c * 0.4).abs()
            } else {
                switching_figs(&[*unit_c])[0][fig_idx] * 1e3
            };
            assert!(
                (wc.value_ma - expected_ma).abs() <= 1e-12 * expected_ma.abs().max(1.0),
                "{tag} {layer} cut provenance: reported {} vs raw {expected_ma}",
                wc.value_ma
            );
        } else {
            assert!(
                !wc.shapes.is_empty(),
                "{tag} {layer} wire entry must record crossed shapes"
            );
            let matched = net
                .sections
                .iter()
                .zip(&sec_unit)
                .filter(|(s, _)| s.layer == layer)
                .any(|(_, (span, unit_c))| {
                    let (mx, my) = span.middle();
                    if ((mx / 1000.0) - wc.x_um).abs() > 1e-9
                        || ((my / 1000.0) - wc.y_um).abs() > 1e-9
                        || ((span.length() / 1000.0) - wc.width_um).abs() > 1e-9
                    {
                        return false;
                    }
                    let raw_per_um = if wc.state == "dc" {
                        (unit_c * 0.4).abs() / (span.length() / 1000.0)
                    } else {
                        (switching_figs(&[*unit_c])[0][fig_idx] * 1e3) / (span.length() / 1000.0)
                    };
                    (wc.value_ma - raw_per_um).abs() <= 1e-12 * raw_per_um.abs().max(1.0)
                });
            assert!(
                matched,
                "{tag} {layer}: wire ({}, {}) w={} val={} failed raw provenance match",
                wc.x_um, wc.y_um, wc.width_um, wc.value_ma
            );
        }
    };

    for size in [MeshSize::UNIT, MeshSize::inv_pow2(1)] {
        let base_net = networks(&base, &rules, size, 3.0, None).expect("base net");
        let (base_unit_sec, base_unit_cut) =
            solve_section_and_cut_currents_ma(&base_net[0], 1, 1.0);
        assert!(
            !base_unit_cut.is_empty(),
            "fixture must exercise cut currents"
        );
        let base_sec_sw =
            switching_figs(&base_unit_sec.iter().map(|(_, c)| *c).collect::<Vec<_>>());
        let base_cut_sw = switching_figs(
            &base_unit_cut
                .iter()
                .map(|(_, _, _, c)| *c)
                .collect::<Vec<_>>(),
        );
        let mut base_factors = base_net[0].face_factor.clone();
        base_factors.sort_by(f64::total_cmp);
        let (base_rep, base_probs) = measure_entering(
            &base,
            &[],
            &rules,
            &tech,
            125.0,
            &[dc.clone(), sw.clone()],
            size,
            3.0,
        )
        .expect("base measure");
        assert!(base_probs.is_empty(), "{base_probs:?}");
        assert!(
            base_rep[0].layers.iter().any(|l| !l.over.is_empty()),
            "fixture must exercise non-empty LayerCurrent.over entries"
        );
        let base_replay = replay_ordered_report(&base_net[0], &base);
        assert_eq!(base_rep[0].layers.len(), base_replay.len());
        for bl in &base_rep[0].layers {
            let br = base_replay
                .iter()
                .find(|r| r.layer == bl.layer)
                .unwrap_or_else(|| panic!("base replay missing layer {}", bl.layer));
            assert_matches_replay("base worst", &bl.layer, &bl.worst, &br.worst);
            assert_wc_provenance("base worst", &bl.layer, &bl.worst, &base_net[0]);
            assert_eq!(bl.over.len(), br.over.len());
            for (ov, eov) in bl.over.iter().zip(&br.over) {
                assert_matches_replay("base over", &bl.layer, ov, eov);
                assert_wc_provenance("base over", &bl.layer, ov, &base_net[0]);
            }
        }

        for t in [Transform::Rot90, Transform::FlipX, Transform::FlipY] {
            let xform = transform_cell(t, &base);
            let x_net = networks(&xform, &rules, size, 3.0, None).expect("xform net");
            assert_eq!(x_net[0].nodes, base_net[0].nodes, "{t:?} size={size:?}");
            let mut x_factors = x_net[0].face_factor.clone();
            x_factors.sort_by(f64::total_cmp);
            assert_eq!(x_factors.len(), base_factors.len());
            for (a, b) in base_factors.iter().zip(&x_factors) {
                assert!(
                    (a - b).abs() <= 1e-12 * a.abs().max(1.0),
                    "{t:?} size={size:?}: factor {a} vs {b}"
                );
            }

            // Compare raw DC AND switching (average, bidirectional, each direction,
            // rms) readouts for EVERY section and EVERY cut within `<= 1e-12`.
            let (x_unit_sec, x_unit_cut) = solve_section_and_cut_currents_ma(&x_net[0], 1, 1.0);
            let x_sec_sw = switching_figs(&x_unit_sec.iter().map(|(_, c)| *c).collect::<Vec<_>>());
            let x_cut_sw =
                switching_figs(&x_unit_cut.iter().map(|(_, _, _, c)| *c).collect::<Vec<_>>());

            let mut x_sec_map: BTreeMap<_, Vec<(f64, [f64; 4])>> = BTreeMap::new();
            for ((sec, (_, cur)), &figs) in x_net[0].sections.iter().zip(&x_unit_sec).zip(&x_sec_sw)
            {
                x_sec_map
                    .entry(span_key(&sec.layer, sec.span))
                    .or_default()
                    .push((cur.abs(), figs));
            }
            for vals in x_sec_map.values_mut() {
                vals.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            let mut exp_sec_map: BTreeMap<_, Vec<(f64, [f64; 4])>> = BTreeMap::new();
            for ((sec, (_, cur)), &figs) in base_net[0]
                .sections
                .iter()
                .zip(&base_unit_sec)
                .zip(&base_sec_sw)
            {
                exp_sec_map
                    .entry(span_key(&sec.layer, transform_span(t, sec.span)))
                    .or_default()
                    .push((cur.abs(), figs));
            }
            for vals in exp_sec_map.values_mut() {
                vals.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            assert_eq!(x_sec_map.len(), exp_sec_map.len(), "{t:?} size={size:?}");
            for (k, exp_vals) in &exp_sec_map {
                let got_vals = x_sec_map
                    .get(k)
                    .unwrap_or_else(|| panic!("missing span {k:?} under {t:?}"));
                assert_eq!(got_vals.len(), exp_vals.len(), "{k:?}");
                for ((g_dc, g_sw), (e_dc, e_sw)) in got_vals.iter().zip(exp_vals) {
                    assert!(
                        (g_dc - e_dc).abs() <= 1e-12 * e_dc.abs().max(1.0),
                        "{t:?} size={size:?} {k:?} DC: {g_dc} vs {e_dc}"
                    );
                    for f in 0..4 {
                        assert!(
                            (g_sw[f] - e_sw[f]).abs() <= 1e-12 * e_sw[f].abs().max(1e-3),
                            "{t:?} size={size:?} {k:?} sw fig {f}: {} vs {}",
                            g_sw[f],
                            e_sw[f]
                        );
                    }
                }
            }

            let mut x_cut_map: BTreeMap<_, Vec<(f64, [f64; 4])>> = BTreeMap::new();
            for ((layer, x_nm, y_nm, cur), &figs) in x_unit_cut.iter().zip(&x_cut_sw) {
                x_cut_map
                    .entry(cut_key(layer, *x_nm, *y_nm))
                    .or_default()
                    .push((cur.abs(), figs));
            }
            let mut exp_cut_map: BTreeMap<_, Vec<(f64, [f64; 4])>> = BTreeMap::new();
            for ((layer, x_nm, y_nm, cur), &figs) in base_unit_cut.iter().zip(&base_cut_sw) {
                let (tx, ty) = transform_pt_f64(t, *x_nm, *y_nm);
                exp_cut_map
                    .entry(cut_key(layer, tx, ty))
                    .or_default()
                    .push((cur.abs(), figs));
            }
            assert_eq!(x_cut_map.len(), exp_cut_map.len(), "{t:?} cuts");
            for (k, exp_vals) in &exp_cut_map {
                let got_vals = x_cut_map
                    .get(k)
                    .unwrap_or_else(|| panic!("missing cut {k:?} under {t:?}"));
                assert_eq!(got_vals.len(), exp_vals.len());
                for ((g_dc, g_sw), (e_dc, e_sw)) in got_vals.iter().zip(exp_vals) {
                    assert!(
                        (g_dc - e_dc).abs() <= 1e-12 * e_dc.abs().max(1.0),
                        "{t:?} size={size:?} cut {k:?} DC: {g_dc} vs {e_dc}"
                    );
                    for f in 0..4 {
                        assert!(
                            (g_sw[f] - e_sw[f]).abs() <= 1e-12 * e_sw[f].abs().max(1e-3),
                            "{t:?} size={size:?} cut {k:?} sw fig {f}: {} vs {}",
                            g_sw[f],
                            e_sw[f]
                        );
                    }
                }
            }

            // Full DC + switching report comparison: worst and over-limit
            // entries match within solver rounding (`ROUNDING` / `TIES`) with
            // exact named and judged raw provenance.
            let (x_rep, x_probs) = measure_entering(
                &xform,
                &[],
                &rules,
                &tech,
                125.0,
                &[dc.clone(), sw.clone()],
                size,
                3.0,
            )
            .expect("xform measure");
            assert!(x_probs.is_empty(), "{x_probs:?}");
            let x_replay = replay_ordered_report(&x_net[0], &xform);
            assert_eq!(x_rep[0].layers.len(), base_rep[0].layers.len());
            assert_eq!(x_rep[0].layers.len(), x_replay.len());
            for (bl, xl) in base_rep[0].layers.iter().zip(&x_rep[0].layers) {
                assert_eq!(bl.layer, xl.layer);
                let xr_layer = x_replay
                    .iter()
                    .find(|r| r.layer == xl.layer)
                    .unwrap_or_else(|| panic!("{t:?} replay missing layer {}", xl.layer));
                assert_matches_replay(
                    &format!("{t:?} worst"),
                    &xl.layer,
                    &xl.worst,
                    &xr_layer.worst,
                );
                let br = bl.worst.judged_ratio.unwrap_or(bl.worst.ratio);
                let xr = xl.worst.judged_ratio.unwrap_or(xl.worst.ratio);
                assert!(
                    (br - xr).abs() <= (ROUNDING + TIES) * br.abs().max(1.0),
                    "{t:?} size={size:?} layer {}: judged worst ratio {br} vs {xr}",
                    bl.layer
                );
                assert_eq!(bl.worst.state, xl.worst.state);
                assert_eq!(bl.worst.figure, xl.worst.figure);
                assert_eq!(bl.worst.resistances, xl.worst.resistances);
                assert_eq!(bl.worst.cuts, xl.worst.cuts);
                assert_eq!(bl.worst.below, xl.worst.below);
                assert_wc_provenance(&format!("{t:?} worst"), &xl.layer, &xl.worst, &x_net[0]);
                assert_eq!(
                    bl.over.len(),
                    xl.over.len(),
                    "{t:?} layer {} over count",
                    bl.layer
                );
                assert_eq!(xl.over.len(), xr_layer.over.len());
                for ((bo, xo), xro) in bl.over.iter().zip(&xl.over).zip(&xr_layer.over) {
                    assert_matches_replay(&format!("{t:?} over"), &xl.layer, xo, xro);
                    let bor = bo.judged_ratio.unwrap_or(bo.ratio);
                    let xor = xo.judged_ratio.unwrap_or(xo.ratio);
                    assert!(
                        (bor - xor).abs() <= (ROUNDING + TIES) * bor.abs().max(1.0),
                        "{t:?} size={size:?} layer {} over judged ratio {bor} vs {xor}",
                        bl.layer
                    );
                    assert_eq!(bo.state, xo.state);
                    assert_eq!(bo.figure, xo.figure);
                    assert_eq!(bo.resistances, xo.resistances);
                    assert_wc_provenance(&format!("{t:?} over"), &xl.layer, xo, &x_net[0]);
                }
            }
        }
    }

    // Ambiguous near-tied-peak bidirectional waveform: verify reflected sign
    // flip matches `figures::over_periods`'s exact branch formula.
    let delta = 1e-13;
    let times = [0.0, 1e-9, 2e-9, 3e-9];
    let w_pos = [1.0 + delta, 1.0 + delta, -1.0, 1.0 + delta];
    let w_neg = [-1.0 + delta, -1.0 + delta, 1.0, -1.0 + delta];
    let resp = Matrix {
        values: &[1.0],
        rows: 1,
        columns: 1,
    };
    let p_pos = Period {
        w: Matrix {
            values: &w_pos,
            rows: 1,
            columns: 4,
        },
        times: &times,
    };
    let p_neg = Period {
        w: Matrix {
            values: &w_neg,
            rows: 1,
            columns: 4,
        },
        times: &times,
    };
    let figs = over_periods(resp, &[p_pos, p_neg]);
    // Columns are [average, each direction, bidirectional, rms].
    assert!(figs[0][2].is_finite() && figs[0][2] > 0.0);
    assert!(figs[1][2].is_finite() && figs[1][2] > 0.0);
    assert!(
        (figs[0][3] - figs[1][3]).abs() <= 1e-12,
        "rms must match across sign flip: {} vs {}",
        figs[0][3],
        figs[1][3]
    );
}

/// Dedicated diagonal reflection fixtures:
/// (i) stepped neck with a `Face` injecting into a diagonal-centered tied cell
///     (`{D_L, D_H}` exchanges bijectively with identical DC readouts under `x -> -x`);
/// (ii) path `a -> r -> b` with sign-symmetric `±∂_G({r})` pruning identically
///      in both orientations;
/// (iii) 9-cell unit mesh with diagonal `(3,5) -> (4,2)` and only `(3,3)` and
///       `(2,4)` source-free, pruning `{D_L, D_H}` in both X-reflected
///       orientations, plus an analogous collapsed axis witness `{C_L, C_H}` test;
/// (iv) pruning-cap fixture below and above `MAX_PRUNE_WITNESSES` /
///      `MAX_PRUNE_SCAN`, verifying identical prune/keep decisions under reflection.
#[test]
fn diagonal_reflection_four_fixtures() {
    // (i) Stepped neck with a Face injecting into the diagonal-centered cell.
    let neck = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 400, 200), "a"),
            shape("m1", rect(200, 100, 600, 300), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(0, 0, 100, 200),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(250, 125, 350, 175),
        }],
    };
    let neck_flip = transform_cell(Transform::FlipX, &neck);
    let n_orig = networks(&neck, &unit_rules(100), MeshSize::UNIT, 3.0, None).expect("neck orig");
    let n_flip =
        networks(&neck_flip, &unit_rules(100), MeshSize::UNIT, 3.0, None).expect("neck flip");
    let mut diag_orig: Vec<f64> = solve_section_currents_ma(&n_orig[0], 1, 1.0)
        .into_iter()
        .filter(|(s, _)| matches!(s, Span::Diagonal { .. }))
        .map(|(_, c)| c.abs())
        .collect();
    let mut diag_flip: Vec<f64> = solve_section_currents_ma(&n_flip[0], 1, 1.0)
        .into_iter()
        .filter(|(s, _)| matches!(s, Span::Diagonal { .. }))
        .map(|(_, c)| c.abs())
        .collect();
    diag_orig.sort_by(f64::total_cmp);
    diag_flip.sort_by(f64::total_cmp);
    assert_eq!(
        diag_orig.len(),
        2,
        "expected both {{D_L, D_H}} variants when tied cell is sourced"
    );
    assert_eq!(diag_orig.len(), diag_flip.len());
    for (a, b) in diag_orig.iter().zip(&diag_flip) {
        assert!(
            (a - b).abs() < 1e-12,
            "bijective {{D_L, D_H}} currents differ: {a} vs {b}"
        );
    }

    // (ii) Path `a -> r -> b` with only `r` source-free: sign-symmetric
    // `±∂_G({r})` prunes identically under X and Y reflection.
    let path_cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 400, 200), "a"),
            shape("m1", rect(200, 100, 600, 400), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(0, 0, 100, 200),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(400, 200, 600, 400),
        }],
    };
    let diags_of = |c: &Cell| -> Vec<Span> {
        networks(c, &unit_rules(200), MeshSize::UNIT, 3.0, None)
            .expect("path")
            .pop()
            .unwrap()
            .sections
            .into_iter()
            .map(|s| s.span)
            .filter(|s| matches!(s, Span::Diagonal { .. }))
            .collect()
    };
    let base_p = diags_of(&path_cell);
    let fx_p = diags_of(&transform_cell(Transform::FlipX, &path_cell));
    let fy_p = diags_of(&transform_cell(Transform::FlipY, &path_cell));
    assert_eq!(base_p.len(), fx_p.len());
    assert_eq!(base_p.len(), fy_p.len());

    // (iii) 9-cell unit mesh `{(3,1),(2,2),(3,2),(4,2),(2,3),(3,3),(2,4),(3,4),(3,5)}`
    // with diagonal `(3,5) -> (4,2)` and only `(3,3)` and `(2,4)` source-free:
    // `{D_L, D_H}` is pruned in BOTH orientations under X reflection.
    let nine_cells = [
        (3, 1),
        (2, 2),
        (3, 2),
        (4, 2),
        (2, 3),
        (3, 3),
        (2, 4),
        (3, 4),
        (3, 5),
    ];
    let sourced_cells = [(3, 1), (2, 2), (3, 2), (4, 2), (2, 3), (3, 4), (3, 5)];
    let nine_mesh_cell = Cell {
        shapes: nine_cells
            .iter()
            .map(|&(x, y)| shape("m1", rect(x, y, x + 1, y + 1), "a"))
            .collect(),
        pins: Vec::new(),
        faces: sourced_cells
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| Face {
                key: i as i64 + 1,
                plate: 0,
                layer: "m1".into(),
                rect: rect(x, y, x + 1, y + 1),
            })
            .collect(),
    };
    let nine_rules = unit_rules(1);
    let has_diag_35_42 = |c: &Cell, t: Option<Transform>| -> bool {
        let target = match t {
            Some(tr) => transform_span(
                tr,
                Span::Diagonal {
                    x0: 3,
                    y0: 5,
                    x1: 4,
                    y1: 2,
                },
            ),
            None => Span::Diagonal {
                x0: 3,
                y0: 5,
                x1: 4,
                y1: 2,
            },
        };
        let built = networks(c, &nine_rules, MeshSize::Unbounded, 3.0, None)
            .expect("9-cell")
            .pop()
            .unwrap();
        assert_eq!(
            built.nodes, 9,
            "fixture must produce exact 9-cell unit mesh"
        );
        built.sections.iter().any(|s| s.span == target)
    };
    assert!(
        !has_diag_35_42(&nine_mesh_cell, None),
        "9-cell mesh must prune (3,5)->(4,2) in original orientation"
    );
    assert!(
        !has_diag_35_42(
            &transform_cell(Transform::FlipX, &nine_mesh_cell),
            Some(Transform::FlipX)
        ),
        "9-cell mesh must prune reflected (3,5)->(4,2) under X reflection"
    );

    // Analogous collapsed axis witness `{C_L, C_H}`: a diagonal whose bounding
    // axis witness has a source-free tied cell straddling the witness chord
    // prunes identically under X reflection.
    let collapsed_witness = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 1_000, 300), "a"),
            shape("m1", rect(400, 100, 1_200, 1_200), "a"),
        ],
        pins: Vec::new(),
        faces: vec![
            Face {
                key: 1,
                plate: 0,
                layer: "m1".into(),
                rect: rect(0, 0, 200, 300),
            },
            Face {
                key: 2,
                plate: 0,
                layer: "m1".into(),
                rect: rect(400, 1_000, 1_200, 1_200),
            },
        ],
    };
    let cw_orig = networks(
        &collapsed_witness,
        &unit_rules(200),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("cw orig");
    let cw_flip = networks(
        &transform_cell(Transform::FlipX, &collapsed_witness),
        &unit_rules(200),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("cw flip");
    let cw_d_orig = cw_orig[0]
        .sections
        .iter()
        .filter(|s| matches!(s.span, Span::Diagonal { .. }))
        .count();
    let cw_d_flip = cw_flip[0]
        .sections
        .iter()
        .filter(|s| matches!(s.span, Span::Diagonal { .. }))
        .count();
    assert_eq!(cw_d_orig, 0);
    assert_eq!(cw_d_flip, 0);

    // (iv) Pruning-cap fixture below and above `MAX_PRUNE_WITNESSES` and
    // `MAX_PRUNE_SCAN` independently: prove below both caps the diagonal is
    // pruned by `WitnessIndex`, above `MAX_PRUNE_WITNESSES` (while under
    // `MAX_PRUNE_SCAN`) it is retained, above `MAX_PRUNE_SCAN` (with only 1
    // fitting candidate, well under `MAX_PRUNE_WITNESSES`) it is retained,
    // and X reflection makes identical prune/keep decisions in every regime.
    let cap_test = |distractors: usize, fitting: bool| -> (bool, bool) {
        let run_one = |flip: bool| -> bool {
            let shapes = vec![
                shape("m1", rect(0, 0, 100, 100), "a"),
                shape("m1", rect(100, 0, 200, 200), "a"),
                shape("m1", rect(200, 90, 300, 200), "a"),
            ];
            let faces = vec![
                Face {
                    key: 1,
                    plate: 0,
                    layer: "m1".into(),
                    rect: rect(0, 0, 10, 100),
                },
                Face {
                    key: 2,
                    plate: 0,
                    layer: "m1".into(),
                    rect: rect(290, 90, 300, 200),
                },
            ];
            let cell = Cell {
                shapes,
                pins: Vec::new(),
                faces,
            };
            let cell = if flip {
                transform_cell(Transform::FlipX, &cell)
            } else {
                cell
            };
            let raw_rects: Vec<Rect> = cell.shapes.iter().map(|s| s.rect).collect();
            let raw_faces: Vec<Rect> = cell.faces.iter().map(|f| f.rect).collect();
            let raw = meshed_raw_for_test(
                &raw_rects,
                MeshSize::Unbounded,
                f64::INFINITY,
                &[],
                &raw_faces,
                &[],
                MOST_CELLS,
                LayerSections::KeepAllDiagonals,
                &mut DiagonalBudget::default(),
            )
            .expect("cap mesh");
            let mut face_roots = std::collections::HashSet::new();
            for f in &raw_faces {
                for c in raw.mesh.over(f) {
                    face_roots.insert(c);
                }
            }
            let graph = RootGraph::build(
                &raw.mesh,
                0,
                &mut |n| n,
                &std::collections::HashSet::new(),
                &HashMap::new(),
                &face_roots,
            );
            let extracted = raw
                .finalize_sections(
                    "m1",
                    "a",
                    0,
                    &mut |n| n,
                    &std::collections::HashSet::new(),
                    &HashMap::new(),
                    &face_roots,
                    LayerSections::KeepAllDiagonals,
                    None,
                    &mut OrthoBudget::default(),
                    &mut DiagonalBudget::default(),
                )
                .expect("finalize");
            let diag = extracted
                .diagonals
                .iter()
                .find(|d| {
                    let s = d.run.span;
                    matches!(s, Span::Diagonal { .. }) && (s.length() - 100.498_756).abs() < 1e-2
                })
                .expect("target diagonal (100,100)->(200,110)");
            let mut witnesses: Vec<crate::mesh::ortho::AxisWitnessFamily> = extracted
                .ortho
                .iter()
                .map(|o| crate::mesh::ortho::AxisWitnessFamily {
                    length: o.run.span.length(),
                    variants: vec![o.run.faces.clone()],
                })
                .collect();
            // Inject synthetic distractor witnesses touching the diagonal's
            // source-free ball without matching its coboundary so we cleanly
            // cross `MAX_PRUNE_WITNESSES` (and `MAX_PRUNE_SCAN`) in both
            // orientations.
            let anchor_face = diag.run.faces[0];
            let d_len = if fitting {
                10.0
            } else {
                diag.run.span.length() * 10.0
            };
            for _ in 0..distractors {
                witnesses.push(crate::mesh::ortho::AxisWitnessFamily {
                    length: d_len,
                    variants: vec![vec![anchor_face]],
                });
            }
            let idx = WitnessIndex::build(&witnesses, false, 1, &graph, &raw.mesh)
                .expect("witness index");
            idx.certifies_diagonal(
                &diag.run.faces,
                diag.run.span.length(),
                1.0,
                &graph,
                &raw.mesh,
            )
        };
        (run_one(false), run_one(true))
    };
    let (below_orig, below_flip) = cap_test(0, true);
    assert!(
        below_orig && below_flip,
        "below MAX_PRUNE_WITNESSES ({MAX_PRUNE_WITNESSES}): both orientations must prune"
    );
    let (above_w_orig, above_w_flip) = cap_test(MAX_PRUNE_WITNESSES + 4, true);
    assert!(
        !above_w_orig && !above_w_flip,
        "above MAX_PRUNE_WITNESSES ({MAX_PRUNE_WITNESSES}): both orientations must decline pruning"
    );
    let (above_s_orig, above_s_flip) = cap_test(MAX_PRUNE_SCAN + 4, false);
    assert!(
        !above_s_orig && !above_s_flip,
        "above MAX_PRUNE_SCAN ({MAX_PRUNE_SCAN}) with 1 fitting witness: both orientations must decline pruning"
    );
}

/// Ensures `RootAnchorOverride` with `pad_coarse = true` keeps piece-local
/// topology valid across offsets in `[0, h_coarse)^2` and never drops cells.
#[test]
fn padded_root_anchor_override_preserves_area_across_shifts() {
    let cell = Cell {
        shapes: vec![shape("m1", rect(0, 0, 4_000, 4_000), "a")],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = unit_rules(250);
    for sx_qnm in [0i64, 250, 1000, 4000] {
        for sy_qnm in [0i64, 500, 3000] {
            let nets = crate::networks_without_sections_with_anchor(
                &cell,
                &rules,
                MeshSize::UNIT,
                3.0,
                None,
                Some(RootAnchorOverride {
                    shift_x_qnm: sx_qnm,
                    shift_y_qnm: sy_qnm,
                    pad_coarse: true,
                }),
            )
            .expect("shifted anchor");
            assert_eq!(nets.len(), 1);
            assert!(nets[0].nodes > 0);
        }
    }
}

/// An interior critical chord passing through a straddling compact via array
/// must neither wrap around the via array's perimeter (which would overcount
/// perpendicular branch inflow divided by chord width) nor emit a partial
/// KCL-violating chord; the via array's flanking `∂B` chords capture the exact
/// wire current instead.
#[test]
fn straddling_via_array_chord_does_not_wrap_around_perimeter() {
    // Horizontal m1 bus [0, 6000] x [0, 1600] with a compact 2x2 via1 array
    // inside [2000, 3200] x [200, 800] (long span 1200 <= bus height 1600), a
    // bottom vertical T-branch entering beneath the via array at x in
    // [2400, 2800] (creating critical lines x = 2400 and x = 2800 straight
    // through the via array), and current fed from the T-branch up into m2
    // through the via array.
    let cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 6000, 1600), "a"),
            shape("m1", rect(2400, -1000, 2800, 0), "a"),
            shape("via1", rect(2000, 200, 2400, 400), "a"),
            shape("via1", rect(2800, 200, 3200, 400), "a"),
            shape("via1", rect(2000, 600, 2400, 800), "a"),
            shape("via1", rect(2800, 600, 3200, 800), "a"),
            shape("m2", rect(1800, 0, 5000, 1600), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m2".into(),
            rect: rect(4600, 200, 5000, 800),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(2400, -1000, 2800, -800),
        }],
    };
    let mut rules = unit_rules(200);
    rules.cuts.insert(
        "via1".to_string(),
        CutRule {
            below: vec!["m1".to_string()],
            above: "m2".to_string(),
            space_nm: 600,
            array_space_nm: 0,
        },
    );
    let nets = networks(&cell, &rules, MeshSize::UNIT, 3.0, None).expect("straddling via array");
    let net = &nets[0];
    // No m1 vertical section should lie strictly inside the compact footprint
    // x in (2000, 3200).
    let interior_m1 = net.sections.iter().any(|s| {
        s.layer == "m1"
            && matches!(
                s.span,
                Span::Axis {
                    axis: Axis::X,
                    at,
                    ..
                } if at > 2000.0 && at < 3200.0
            )
    });
    assert!(
        !interior_m1,
        "interior critical chord through straddling via1 footprint must be skipped"
    );
    // All 1.0 mA from Face 1 enters the via1 footprint directly from the bottom
    // T-branch (y = 0) and zero net horizontal current flows past the flanks
    // x = 2000 and x = 3200; verify max m1 vertical-section current density is
    // bounded far below 1.0 mA / 1.0 um (no perimeter wrap-around).
    let currents = solve_section_currents_ma(net, 1, 1.0);
    let max_m1_vert_density = net
        .sections
        .iter()
        .zip(&currents)
        .filter(|(s, _)| s.layer == "m1" && matches!(s.span, Span::Axis { axis: Axis::X, .. }))
        .map(|(s, (_, cur))| cur.abs() / (s.span.length() / 1000.0))
        .fold(0.0f64, f64::max);
    assert!(
        max_m1_vert_density < 0.25,
        "unexpectedly high vertical current density {max_m1_vert_density} mA/um"
    );
}

/// Post-cut orthogonal-split pruning on a double-sided comb with centerline
/// contacts prunes redundant long across-bus diagonals symmetrically under
/// 90° rotation and X/Y reflection while keeping every local corner diagonal.
#[test]
fn double_sided_comb_orthogonal_split_pruning_is_effective_and_symmetric() {
    let mut shapes = vec![shape("m1", rect(0, 1000, 18_000, 2000), "a")];
    for k in 0..18i64 {
        let x = 200 + 1000 * k;
        shapes.push(shape("m1", rect(x, 0, x + 200, 1000), "a"));
        shapes.push(shape("m1", rect(x, 2000, x + 200, 3000), "a"));
    }
    for k in 0..34i64 {
        let x = 300 + 500 * k;
        shapes.push(shape("via1", rect(x, 1400, x + 200, 1600), "a"));
    }
    shapes.push(shape("m2", rect(0, 1300, 18_000, 1700), "a"));
    let base = Cell {
        shapes,
        pins: vec![Pin {
            net: "a".into(),
            layer: "m2".into(),
            rect: rect(8_800, 1400, 9_200, 1600),
        }],
        faces: Vec::new(),
    };
    let mut rules = unit_rules(200);
    rules.cuts.insert(
        "via1".to_string(),
        CutRule {
            below: vec!["m1".to_string()],
            above: "m2".to_string(),
            space_nm: 100,
            array_space_nm: 0,
        },
    );
    let diag_count = |cell: &Cell| -> usize {
        let nets = networks(cell, &rules, MeshSize::UNIT, 3.0, None).expect("comb");
        nets[0]
            .sections
            .iter()
            .filter(|s| s.layer == "m1" && matches!(s.span, Span::Diagonal { .. }))
            .count()
    };
    let d_orig = diag_count(&base);
    // 18 top and 18 bottom fingers produce 18 * 17 = 306 visible opposing
    // diagonals; post-cut orthogonal-split pruning should eliminate the vast
    // majority of long diagonals across the bus.
    assert!(
        d_orig < 80,
        "expected strong orthogonal-split pruning on 306-diagonal comb, got {d_orig}"
    );
    for tf in [Transform::Rot90, Transform::FlipX, Transform::FlipY] {
        let d_tf = diag_count(&transform_cell(tf, &base));
        assert_eq!(
            d_tf, d_orig,
            "comb diagonal count must be invariant under {tf:?} ({d_tf} vs {d_orig})"
        );
    }
}

/// Orthogonal-split diagonal pruning must:
/// 1. Respect `multi_factor > 1.0` conservatively across both rising and
///    falling orientations (preserving directional peak-tie waveforms and
///    exact reflection invariance); and
/// 2. Never unsoundly prune a diagonal whose split line straddles a leaking
///    boundary exit or whose endpoint corner cell touches an ambiguous outside
///    quadrant.
#[test]
fn ortho_split_pruner_preserves_rising_horizontal_sign_and_rejects_leaking_straddlers() {
    // 1. Vertical jog with SW-exterior `(1000, 1000)` and NE-exterior
    //    `(2000, 2000)` (diagonal length ~1414 nm): horizontal split at
    //    `y_s = 1500` plus the two 200 nm overhang chords totals `1400 nm < 1414 nm`
    //    at `multi_factor = 1.0`, while `1400 * 2.0 > 1414` keeps the diagonal
    //    identically in both rising and Y-reflected falling orientations.
    let rising_jog = [
        rect(1000, 0, 2000, 1000),
        rect(500, 1000, 1000, 1200),
        rect(1000, 1000, 2000, 2000),
        rect(2000, 1800, 2500, 2000),
        rect(1000, 2000, 2000, 3000),
    ];
    let rising_cell = Cell {
        shapes: rising_jog.iter().map(|&r| shape("m1", r, "a")).collect(),
        pins: vec![
            Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: rect(1200, 0, 1800, 200),
            },
            Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: rect(1200, 2800, 1800, 3000),
            },
        ],
        faces: Vec::new(),
    };
    let rules = unit_rules(200);
    let count_diags = |cell: &Cell, mode: crate::LayerSections| -> usize {
        let mut overrides = HashMap::new();
        overrides.insert("m1".to_string(), mode);
        let mut found = Vec::new();
        crate::each_network_with_budgets(
            cell,
            &rules,
            MeshSize::UNIT,
            3.0,
            None,
            mode,
            Some(&overrides),
            crate::NetworkBudgets::collecting(),
            |net| {
                found.push(net);
                Ok::<(), std::convert::Infallible>(())
            },
        )
        .expect("build");
        found[0]
            .sections
            .iter()
            .filter(|s| s.layer == "m1" && matches!(s.span, Span::Diagonal { .. }))
            .count()
    };
    assert_eq!(
        count_diags(&rising_cell, crate::LayerSections::KeepAllDiagonals),
        1,
        "fixture must contain exactly one rising diagonal"
    );
    assert_eq!(
        count_diags(&rising_cell, crate::LayerSections::CurrentDensity(1.0)),
        0,
        "multi-section orthogonal split (1000 + 200 + 200 = 1400 < 1414) prunes at factor 1.0"
    );
    assert_eq!(
        count_diags(&rising_cell, crate::LayerSections::CurrentDensity(2.0)),
        1,
        "multi-section orthogonal split must be kept when sum * multi_factor > diag_len"
    );
    let falling_cell = transform_cell(Transform::FlipY, &rising_cell);
    assert_eq!(
        count_diags(&falling_cell, crate::LayerSections::CurrentDensity(1.0)),
        0,
        "Y-reflected falling diagonal matches factor-1.0 pruning"
    );
    assert_eq!(
        count_diags(&falling_cell, crate::LayerSections::CurrentDensity(2.0)),
        1,
        "Y-reflected falling diagonal matches factor-2.0 retention"
    );

    // 2. Stepped frame with a narrow notch right next to `(x0, y0)` and a
    //    south branch exiting beside a candidate split line: current density
    //    pruning must match the exact unpruned worst-section current density
    //    across all diagonals.
    let notched = Cell {
        shapes: vec![
            shape("m1", rect(-400, 0, 1000, 1000), "a"),
            shape("m1", rect(-400, -400, -100, 0), "a"),
            shape("m1", rect(450, -400, 650, 0), "a"),
            shape("m1", rect(1000, 0, 1400, 1000), "a"),
            shape("m1", rect(0, 1000, 1000, 1400), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(450, -400, 650, -250),
        }],
        faces: vec![
            Face {
                key: 1,
                plate: 1,
                layer: "m1".into(),
                rect: rect(-400, -400, -100, -250),
            },
            Face {
                key: 2,
                plate: 3,
                layer: "m1".into(),
                rect: rect(1200, 200, 1400, 800),
            },
        ],
    };
    let max_density = |mode: crate::LayerSections| -> f64 {
        let mut overrides = HashMap::new();
        overrides.insert("m1".to_string(), mode);
        let mut nets = Vec::new();
        crate::each_network_with_budgets(
            &notched,
            &rules,
            MeshSize::UNIT,
            3.0,
            None,
            mode,
            Some(&overrides),
            crate::NetworkBudgets::collecting(),
            |net| {
                nets.push(net);
                Ok::<(), std::convert::Infallible>(())
            },
        )
        .expect("notched");
        solve_section_currents_ma(&nets[0], 1, 1.0)
            .into_iter()
            .map(|(span, cur)| cur.abs() / span.length())
            .fold(0.0_f64, f64::max)
    };
    let d_pruned = max_density(crate::LayerSections::CurrentDensity(1.0));
    let d_kept = max_density(crate::LayerSections::KeepAllDiagonals);
    assert!(
        (d_pruned - d_kept).abs() <= 1e-12,
        "orthogonal-split pruning must preserve exact worst current density: pruned={d_pruned}, kept={d_kept}"
    );
}

/// Past `2^53 nm`, `Span::Axis` preserves exact integer endpoints (`[T+1, T+6]`
/// keeps width `5 nm`, not `6 nm`), so `OrthoSplitPruner` sums exact widths
/// matching `Span::Axis::length()` and prunes identically at `T = 0` and
/// `T = 2^53` (`5 + 1 + 1 = 7 <= sqrt(61)`).
#[test]
fn ortho_split_pruner_preserves_exact_axis_width_past_2_to_53() {
    let rules = unit_rules(1);
    let build_info = |t: i64, mode: LayerSections| -> (bool, Vec<f64>) {
        let cell = Cell {
            shapes: vec![
                shape("m1", rect(0, t + 1, 10, t + 6), "a"),
                shape("m1", rect(2, t - 2, 3, t + 1), "a"),
                shape("m1", rect(7, t + 6, 8, t + 8), "a"),
            ],
            pins: Vec::new(),
            faces: vec![
                Face {
                    key: 1,
                    plate: 0,
                    layer: "m1".into(),
                    rect: rect(2, t + 4, 4, t + 6),
                },
                Face {
                    key: 2,
                    plate: 0,
                    layer: "m1".into(),
                    rect: rect(6, t + 1, 8, t + 4),
                },
                Face {
                    key: 3,
                    plate: 1,
                    layer: "m1".into(),
                    rect: rect(2, t - 2, 3, t + 1),
                },
                Face {
                    key: 4,
                    plate: 2,
                    layer: "m1".into(),
                    rect: rect(7, t + 6, 8, t + 8),
                },
            ],
        };
        let mut overrides = HashMap::new();
        overrides.insert("m1".to_string(), mode);
        let mut nets = Vec::new();
        crate::each_network_with_budgets(
            &cell,
            &rules,
            MeshSize::Unbounded,
            f64::INFINITY,
            None,
            mode,
            Some(&overrides),
            crate::NetworkBudgets::collecting(),
            |net| {
                nets.push(net);
                Ok::<(), std::convert::Infallible>(())
            },
        )
        .expect("build");
        let target = Span::Diagonal {
            x0: 2,
            y0: t + 1,
            x1: 8,
            y1: t + 6,
        };
        let has_diag = nets[0].sections.iter().any(|s| s.span == target);
        let x_widths: Vec<f64> = nets[0]
            .sections
            .iter()
            .filter_map(|s| match s.span {
                Span::Axis { axis: Axis::X, .. } => Some(s.length()),
                _ => None,
            })
            .collect();
        (has_diag, x_widths)
    };
    let (has_0_keep, w_0) = build_info(0, LayerSections::KeepAllDiagonals);
    let (has_0_prune, _) = build_info(0, LayerSections::CurrentDensity(1.0));
    let (has_hi_keep, w_hi) = build_info(1i64 << 53, LayerSections::KeepAllDiagonals);
    let (has_hi_prune, _) = build_info(1i64 << 53, LayerSections::CurrentDensity(1.0));
    assert!(
        has_0_keep,
        "at T=0, diagonal (2,1)->(8,6) must exist before pruning"
    );
    assert!(
        !has_0_prune,
        "at T=0, split width 5+1+1=7 <= sqrt(61) prunes diagonal"
    );
    assert!(has_hi_keep, "at T=2^53, diagonal must exist before pruning");
    assert!(
        !has_hi_prune,
        "at T=2^53, exact integer Span::Axis keeps 5+1+1=7 <= sqrt(61) so pruning is translation-invariant"
    );
    assert_eq!(
        w_0, w_hi,
        "Span::Axis lengths must be translation-invariant past 2^53"
    );
    assert!(
        w_hi.contains(&5.0),
        "vertical bus chord must report exact 5.0 nm width"
    );
}

/// Critical-chord completion must reject a chord whenever any cell of a cut or
/// pin root geometrically straddles `at` (`c_lo < at < c_hi`), even when the
/// straddling cell's center lies strictly on one side of `at`.
#[test]
fn critical_chord_rejects_geometrically_straddling_cut_even_when_center_is_one_sided() {
    let cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 12, 12), "a"),
            shape("via1", rect(2, 2, 6, 6), "a"),
            shape("m2", rect(2, 2, 6, 6), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m2".into(),
            rect: rect(2, 2, 6, 6),
        }],
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(3, 10, 4, 12),
        }],
    };
    let rules = unit_rules(4);
    let built = networks(&cell, &rules, MeshSize::UNIT, 3.0, None).expect("build");
    let has_x3 = built[0].sections.iter().any(|s| {
        s.layer == "m1"
            && matches!(
                s.span,
                Span::Axis {
                    axis: Axis::X,
                    at,
                    ..
                } if (at - 3.0).abs() < 1e-9
            )
    });
    assert!(
        !has_x3,
        "critical chord x=3 must not wrap the geometrically straddling cut root [2,6]^2"
    );
}

/// Fixed-offset `poly` sampling must sweep active cells in `O(K log K)` rather
/// than scanning all cells per interval, charge strip-BVH clearance and port
/// queries, and charge both step work and stored `SectionEnds` entries beyond
/// non-poly section extraction.
#[test]
fn poly_fixed_offset_sampling_runs_near_linear_and_charges_ortho_budget() {
    let bar = rect(0, 0, 2, 16_384);
    let raw = meshed_raw_for_test(
        &[bar],
        MeshSize::UNIT,
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut DiagonalBudget::default(),
    )
    .expect("tall poly bar mesh");
    let empty_cuts = std::collections::HashSet::new();
    let empty_pins = HashMap::new();
    let empty_faces = std::collections::HashSet::new();

    // Measure exact non-poly (`"m1"`) steps and faces so our tight `"poly"`
    // budgets strictly exceed non-poly extraction and fail specifically during
    // fixed-offset `SectionEnds` sampling and storage.
    let mut m1_ortho = OrthoBudget::default();
    raw.finalize_sections(
        "m1",
        "a",
        0,
        &mut |n| n,
        &empty_cuts,
        &empty_pins,
        &empty_faces,
        LayerSections::KeepAllDiagonals,
        None,
        &mut m1_ortho,
        &mut DiagonalBudget::default(),
    )
    .expect("m1 extraction succeeds");
    let m1_steps = crate::mesh::MOST_ORTHO_STEPS - m1_ortho.steps_left;
    let m1_faces = crate::mesh::MOST_SECTION_FACES - m1_ortho.faces_left;

    // Default budget succeeds quickly and populates fixed-offset `SectionEnds`.
    let mut poly_ortho = OrthoBudget::default();
    let ok = raw
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            Some(1.0),
            &mut poly_ortho,
            &mut DiagonalBudget::default(),
        )
        .expect("tall poly bar succeeds under default OrthoBudget");
    let poly_steps = crate::mesh::MOST_ORTHO_STEPS - poly_ortho.steps_left;
    let poly_faces = crate::mesh::MOST_SECTION_FACES - poly_ortho.faces_left;
    assert!(
        ok.ortho.iter().any(|s| s.ends.is_some()),
        "poly bar must emit SectionEnds"
    );
    assert!(
        poly_steps > m1_steps + 10_000,
        "poly sampling must charge OrthoBudget::steps_left beyond m1 ({poly_steps} vs {m1_steps})"
    );
    assert!(
        poly_faces > m1_faces + 10_000,
        "poly SectionEnds storage must charge OrthoBudget::faces_left beyond m1 ({poly_faces} vs {m1_faces})"
    );

    // Budget right above `m1_steps` passes `"m1"` but refuses `"poly"` during sampling.
    let mut tight_steps = OrthoBudget {
        steps_left: m1_steps + 10,
        faces_left: crate::mesh::MOST_SECTION_FACES,
    };
    let err_steps = raw
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            Some(1.0),
            &mut tight_steps,
            &mut DiagonalBudget::default(),
        )
        .err()
        .expect("step budget just above m1 must refuse during poly sampling");
    assert!(matches!(err_steps, Raised::Memory(_)), "{err_steps:?}");

    // Budget right above `m1_faces` passes `"m1"` but refuses `"poly"` on SectionEnds storage.
    let mut tight_faces = OrthoBudget {
        steps_left: crate::mesh::MOST_ORTHO_STEPS,
        faces_left: m1_faces + 10,
    };
    let err_faces = raw
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            Some(1.0),
            &mut tight_faces,
            &mut DiagonalBudget::default(),
        )
        .err()
        .expect("face budget just above m1 must refuse poly SectionEnds storage");
    assert!(matches!(err_faces, Raised::Memory(_)), "{err_faces:?}");

    // Diagonal open-port sampling: 500 adjacent horizontal strips merge into a
    // single vertical chord along the port line `x = 100`. Verify `sample_open_port`
    // charges strip-BVH traversal and merge steps to `DiagonalBudget::steps_left`
    // rather than charging only the 1 merged chord.
    let mut comb = vec![
        rect(0, 0, 100, 10_000),
        rect(100, 0, 200, 10_000),
        rect(200, 9_800, 300, 10_000),
        rect(-100, 0, 0, 200),
    ];
    for i in 0..500i64 {
        let y0 = i * 20;
        comb.push(rect(200, y0, 240, y0 + 10));
    }
    let raw_comb = meshed_raw_for_test(
        &comb,
        MeshSize::int(1_000),
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut DiagonalBudget::default(),
    )
    .expect("poly comb");
    let mut m1_diag_b = DiagonalBudget::default();
    raw_comb
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            None,
            &mut OrthoBudget::default(),
            &mut m1_diag_b,
        )
        .expect("m1 comb");
    let m1_diag_steps = crate::mesh::MOST_DIAGONAL_STEPS - m1_diag_b.steps_left;
    let mut poly_diag_b = DiagonalBudget::default();
    raw_comb
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            Some(100.0),
            &mut OrthoBudget::default(),
            &mut poly_diag_b,
        )
        .expect("poly comb");
    let poly_diag_steps = crate::mesh::MOST_DIAGONAL_STEPS - poly_diag_b.steps_left;
    assert!(
        poly_diag_steps > m1_diag_steps + 500,
        "diagonal port sampling must charge strip-BVH traversal & merge work ({poly_diag_steps} vs {m1_diag_steps})"
    );
    let mut tight_diag = DiagonalBudget {
        steps_left: m1_diag_steps + 100,
        ..DiagonalBudget::default()
    };
    let err_diag = raw_comb
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            Some(100.0),
            &mut OrthoBudget::default(),
            &mut tight_diag,
        )
        .err()
        .expect("tight diagonal step budget must refuse during strip-BVH port sampling");
    assert!(matches!(err_diag, Raised::Memory(_)), "{err_diag:?}");
}

/// Pin-`Face` isolation must use indexed spatial lookups inside a piece so a
/// single bar carrying thousands of separated pins and faces scales near-linearly
/// (`O(N log N)`, ratio `< 2.5x` when doubling `N` rather than `4x`) in both
/// positive-size and no-size modes.
#[test]
fn pin_face_isolation_handles_many_separated_pins_and_faces_without_quadratic_scans() {
    let measure_work = |n: i64, h_fine: Option<Dyadic>| -> (usize, usize) {
        let pitch: i64 = 400;
        let bar = rect(0, 0, n * pitch, 200);
        let mut face_rects = Vec::with_capacity(n as usize);
        let mut pin_pts = Vec::with_capacity(n as usize);
        for i in 0..n {
            let x0 = i * pitch + 50;
            let x1 = x0 + 200;
            face_rects.push(rect(x0, 0, x1, 200));
            pin_pts.push((i128::from(x0 + 50 + x1 - 50), 200));
        }
        let union =
            crate::mesh::union_sweep::build_piece_union(&[bar], &mut DiagonalBudget::default())
                .expect("bar union");
        let features = build_piece_features(&union, &[], &face_rects, &pin_pts, h_fine, 1, 0)
            .expect("features");
        let cap = 4_000_000usize;
        let mut work_left = cap;
        let qt = super::build_quadtree_with_isolation_work(
            &union,
            &features,
            h_fine,
            3.0,
            MOST_CELLS,
            3,
            None,
            &mut work_left,
        )
        .expect("indexed isolation must stay well within sub-quadratic work cap");
        (cap - work_left, qt.leaves.len())
    };
    for h_fine in [dyadic_int(200), None] {
        // Use exact powers of two (`1,024` and `2,048`) so both bars share
        // identical root-anchor alignment relative to the `400 nm` pitch.
        let (work_1k, leaves_1k) = measure_work(1_024, h_fine);
        let (work_2k, leaves_2k) = measure_work(2_048, h_fine);
        assert!(leaves_1k > 1_024 && leaves_2k > 2_048);
        // Doubling N from 1,024 to 2,048 scales by ~4x for quadratic scans
        // and ~2.1x for `O(N log N)` BVH-indexed isolation.
        let ratio = (work_2k as f64) / (work_1k as f64);
        assert!(
            ratio < 2.5,
            "h_fine={h_fine:?}: expected near-linear scaling (< 2.5x), got {work_1k} -> {work_2k} ({ratio:.2}x)"
        );
        assert!(
            work_2k < 3_500_000,
            "h_fine={h_fine:?}: expected total work < 1_500_000 (vs >= 4M quadratic), got {work_2k}"
        );
    }

    let n: i64 = 2_000;
    let pitch: i64 = 400;
    let bar = rect(0, 0, n * pitch, 200);
    let mut pins = Vec::with_capacity(n as usize);
    let mut faces = Vec::with_capacity(n as usize);
    for i in 0..n {
        let x0 = i * pitch + 50;
        let x1 = x0 + 200;
        faces.push(Face {
            key: i + 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(x0, 0, x1, 200),
        });
        pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(x0 + 50, 50, x1 - 50, 150),
        });
    }
    let cell = Cell {
        shapes: vec![shape("m1", bar, "a")],
        pins,
        faces,
    };
    let rules = unit_rules(200);
    for size in [MeshSize::UNIT, MeshSize::Unbounded] {
        let built =
            crate::networks_without_sections(&cell, &rules, size, 3.0, None).expect("isolated bar");
        assert_eq!(built.len(), 1);
        assert!(
            built[0].nodes > (n as usize) * 2,
            "size={size:?}: every pin/face pair must remain isolated without shorting"
        );
    }
}

/// Pin-`Face` isolation must never materialize a quadratic Cartesian clipping
/// grid inside a leaf before the cell limit applies: a single leaf holding a
/// pin on one face plus hundreds of crossing vertical and horizontal face strips
/// elsewhere in the leaf must complete isolation in linear strip work and refuse
/// cleanly against `max_cells`.
#[test]
fn pin_face_isolation_avoids_quadratic_clipping_grid_before_cell_limit() {
    let square = rect(0, 0, 10_000, 10_000);
    let mut face_rects = vec![rect(0, 0, 1_000, 1_000)];
    let pin_rects = [rect(200, 200, 800, 800)];
    for i in 0..500i64 {
        let c = 2_000 + i * 10;
        face_rects.push(rect(c, 2_000, c + 5, 9_000));
        face_rects.push(rect(2_000, c, 9_000, c + 5));
    }
    let union =
        crate::mesh::union_sweep::build_piece_union(&[square], &mut DiagonalBudget::default())
            .expect("square union");
    let pin_pts: Vec<(i128, i128)> = pin_rects
        .iter()
        .map(|r| {
            (
                i128::from(r.x0) + i128::from(r.x1),
                i128::from(r.y0) + i128::from(r.y1),
            )
        })
        .collect();
    // Single quadtree leaf (`10_000 nm` integer and `10_000.5 nm` fractional dyadic):
    // full Cartesian clipping would have `>= 1000 x 1000 = 1_000_000` subrects,
    // exceeding `max_cells = 50_000`. Isolation must avoid materializing that
    // grid and stay well below 100_000 work units, then clipping must refuse.
    for size in [MeshSize::int(10_000), MeshSize::dyadic(20_001, 1)] {
        let h_fine = size.into_dyadic().expect("dyadic");
        let features = build_piece_features(&union, &[], &face_rects, &pin_pts, h_fine, 1, 0)
            .expect("features");
        let cap = 100_000usize;
        let mut work_left = cap;
        let _qt = super::build_quadtree_with_isolation_work(
            &union,
            &features,
            h_fine,
            3.0,
            50_000,
            3,
            None,
            &mut work_left,
        )
        .expect("isolation must probe without materializing quadratic subrect grid");
        assert!(
            cap - work_left < cap,
            "size={size:?}: isolation must stay within linear work bound"
        );
        let err = meshed_raw_for_test(
            &[square],
            size,
            3.0,
            &[],
            &face_rects,
            &pin_pts,
            50_000,
            LayerSections::None,
            &mut DiagonalBudget::default(),
        )
        .err()
        .expect("clipping must refuse 1M-subrect grid against max_cells=50_000");
        assert!(matches!(err, Raised::Memory(_)), "size={size:?}: {err:?}");
    }
}

/// World-edge conversion rounds `o2 / 2 + local` without truncating high bits
/// on large shift counts, preserving exact edges past `2^53` and exact
/// `Mesh::at` queries near small powers of two for fractional dyadic sizes.
#[test]
fn dyadic_world_edges_avoid_double_rounding_past_2_to_53() {
    assert_eq!(
        crate::mesh::coords::sum_half_int_and_f64(-24, 2f64.powi(-125)),
        -12.0,
        "large negative exponent must not truncate high bits of half_int"
    );
    assert_eq!(
        crate::mesh::coords::sum_half_int_and_f64(24, -2f64.powi(-125)),
        12.0,
        "symmetric positive half_int must not truncate high bits"
    );
    let tiny_mesh = meshed_raw_for_test(
        &[rect(0, 0, 24, 24)],
        MeshSize::dyadic(49, 1),
        3.0,
        &[],
        &[rect(0, 0, 12, 24)],
        &[],
        MOST_CELLS,
        LayerSections::None,
        &mut DiagonalBudget::default(),
    )
    .expect("dyadic [0,24]^2 mesh");
    let hits = tiny_mesh.mesh.at(2f64.powi(-125), 12.0);
    assert!(
        hits.iter()
            .any(|&h| tiny_mesh.mesh.cells[h][0] == 0.0 && tiny_mesh.mesh.cells[h][2] == 12.0),
        "Mesh::at(2^-125, 12) must hit the [0,12] cell; got {hits:?}"
    );

    let t: i64 = 1i64 << 53;
    let bar = rect(t, 0, t + 6, 2);
    let face = rect(t + 2, 0, t + 4, 2);
    let raw = meshed_raw_for_test(
        &[bar],
        MeshSize::dyadic(13, 1),
        3.0,
        &[],
        &[face],
        &[],
        MOST_CELLS,
        LayerSections::None,
        &mut DiagonalBudget::default(),
    )
    .expect("representable world edges T+2 and T+4 must not falsely overflow");
    let exp_lo = (t + 2) as f64;
    let exp_hi = (t + 4) as f64;
    assert!(
        raw.mesh
            .cells
            .iter()
            .any(|c| c[0] == exp_lo && c[2] == exp_hi),
        "clipped face cell must preserve exact world edges [{exp_lo}, {exp_hi}]"
    );
}

/// Fixed-offset `poly` sampling must use orientation-invariant per-axis
/// tolerances capped below chord length so a narrow chord near the far end of a
/// `10^12 nm` bar retains identical `SectionEnds` before and after X-reflection.
#[test]
fn poly_sampling_tolerance_is_reflection_invariant_on_long_narrow_bar() {
    let span: i64 = 1_000_000_000_000;
    let run_one = |flip: bool| -> Vec<(f64, Vec<f64>)> {
        let mut rects = vec![rect(0, 0, span, 2)];
        let mut faces = vec![rect(span - 10, 0, span, 2)];
        if flip {
            rects[0] = transform_rect(Transform::FlipX, rects[0]);
            faces[0] = transform_rect(Transform::FlipX, faces[0]);
        }
        let raw = meshed_raw_for_test(
            &rects,
            MeshSize::Unbounded,
            f64::INFINITY,
            &[],
            &faces,
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut DiagonalBudget::default(),
        )
        .expect("long narrow poly bar");
        let fin = raw
            .finalize_sections(
                "poly",
                "a",
                0,
                &mut |n| n,
                &std::collections::HashSet::new(),
                &HashMap::new(),
                &std::collections::HashSet::new(),
                LayerSections::KeepAllDiagonals,
                Some(2.0),
                &mut OrthoBudget::default(),
                &mut DiagonalBudget::default(),
            )
            .expect("finalize long narrow bar");
        fin.ortho
            .iter()
            .filter_map(|s| {
                let (low, high) = s.ends.as_ref()?;
                let mut w: Vec<f64> = low.iter().chain(high.iter()).map(|&(_, v)| v).collect();
                w.sort_by(f64::total_cmp);
                Some((s.run.span.length(), w))
            })
            .collect()
    };
    let orig = run_one(false);
    let flip = run_one(true);
    assert!(
        !orig.is_empty(),
        "original orientation must emit non-empty fixed-offset SectionEnds at x = 10^12 - 10"
    );
    assert_eq!(
        orig.len(),
        flip.len(),
        "X-reflection must emit identical count of SectionEnds"
    );
    for ((lo, wo), (lf, wf)) in orig.iter().zip(&flip) {
        assert!((lo - lf).abs() <= 1e-12);
        assert_eq!(wo.len(), wf.len());
        for (a, b) in wo.iter().zip(wf) {
            assert!((a - b).abs() <= 1e-12, "weight mismatch {a} vs {b}");
        }
    }
}

/// When a tied `poly` diagonal retains both `{D_L, D_H}` variants,
/// `DiagonalBudget::faces_left` must charge `SectionEnds` storage for BOTH
/// cloned copies rather than charging once.
#[test]
fn poly_tied_diagonal_charges_section_ends_for_both_emitted_variants() {
    // `[0,200]x[100,400] U [100,400]x[0,200]` has `[0,400]^2` bbox (exact
    // 100x100 leaves at `h_fine = 100`), SW-out corner `(100, 100)`, NE-out
    // corner `(200, 200)`, and a single diagonal-centered (`side == 0`) cell
    // `[100, 200]^2`.
    let rects = vec![rect(0, 100, 200, 400), rect(100, 0, 400, 200)];
    let faces = vec![rect(100, 100, 200, 200)];
    let raw = meshed_raw_for_test(
        &rects,
        MeshSize::int(100),
        3.0,
        &[],
        &faces,
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut DiagonalBudget::default(),
    )
    .expect("poly tied diagonal mesh");
    let empty_cuts = std::collections::HashSet::new();
    let empty_pins = HashMap::new();
    // Mark cell `[100,200]^2` sourced via `face_roots` so `D_L` and `D_H`
    // do not collapse and both variants are retained on `m1` and `poly`.
    let tied_cell = raw
        .mesh
        .cells
        .iter()
        .position(|c| c[0] == 100.0 && c[1] == 100.0 && c[2] == 200.0 && c[3] == 200.0)
        .expect("tied cell [100,200]^2");
    let mut face_roots = std::collections::HashSet::new();
    face_roots.insert(tied_cell);

    let mut m1_b = DiagonalBudget::default();
    let m1_fin = raw
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &face_roots,
            LayerSections::KeepAllDiagonals,
            None,
            &mut OrthoBudget::default(),
            &mut m1_b,
        )
        .expect("m1 tied diag");
    assert_eq!(m1_fin.diagonals.len(), 2, "must retain both D_L and D_H");
    let m1_faces = crate::mesh::MOST_DIAGONAL_FACES - m1_b.faces_left;

    let mut poly_b = DiagonalBudget::default();
    let poly_fin = raw
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &face_roots,
            LayerSections::KeepAllDiagonals,
            Some(100.0),
            &mut OrthoBudget::default(),
            &mut poly_b,
        )
        .expect("poly tied diag");
    assert_eq!(
        poly_fin.diagonals.len(),
        2,
        "poly must retain both D_L and D_H"
    );
    let poly_faces = crate::mesh::MOST_DIAGONAL_FACES - poly_b.faces_left;
    let stored_ends: usize = poly_fin
        .diagonals
        .iter()
        .map(|d| d.low_end.len() + d.high_end.len())
        .sum();
    assert!(stored_ends > 0);
    assert_eq!(
        poly_faces - m1_faces,
        stored_ends,
        "DiagonalBudget::faces_left must charge ends for both emitted variants"
    );
    let mut tight = DiagonalBudget {
        faces_left: poly_faces - 1,
        ..DiagonalBudget::default()
    };
    let err = raw
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &face_roots,
            LayerSections::KeepAllDiagonals,
            Some(100.0),
            &mut OrthoBudget::default(),
            &mut tight,
        )
        .err()
        .expect("budget one face below total stored ends must refuse");
    assert!(matches!(err, Raised::Memory(_)), "{err:?}");
}

/// Collapsing a KCL-equivalent diagonal tie pair `{D_L, D_H}` whose variants
/// have different face counts (`|D_L| != |D_H|`) must charge
/// `max(|D_L|, |D_H|)` so X-reflection accepts and refuses identically at every
/// `DiagonalBudget::faces_left`.
#[test]
fn collapsed_diagonal_tie_budget_is_reflection_invariant() {
    // `[0,200]x[100,400] U [100,400]x[0,200]` has `[0,400]^2` bbox (exact
    // 100x100 leaves at `h_fine = 100`), SW-out corner `(100, 100)`, NE-out
    // corner `(200, 200)`, and a single source-free diagonal-centered
    // (`side == 0`) cell `[100,200]^2`. Leaf-local clipping of `[100,150]x[0,100]`
    // splits only its south neighbor into 2 cells, giving 2 Low faces vs 3 High
    // faces (`|D_L| = 3 != |D_H| = 2`) while collapsing via `±∂_G({tied})`.
    let make_raw = |flip: bool| {
        let mut rects = vec![rect(0, 100, 200, 400), rect(100, 0, 400, 200)];
        let mut faces = vec![rect(100, 0, 150, 100)];
        if flip {
            for r in &mut rects {
                *r = transform_rect(Transform::FlipX, *r);
            }
            for f in &mut faces {
                *f = transform_rect(Transform::FlipX, *f);
            }
        }
        meshed_raw_for_test(
            &rects,
            MeshSize::int(100),
            3.0,
            &[],
            &faces,
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut DiagonalBudget::default(),
        )
        .expect("diag tie mesh")
    };
    let raw_orig = make_raw(false);
    let raw_flip = make_raw(true);
    let empty_cuts = std::collections::HashSet::new();
    let empty_pins = HashMap::new();
    let empty_faces = std::collections::HashSet::new();

    let mut b_orig = DiagonalBudget::default();
    let mut b_flip = DiagonalBudget::default();
    let fin_orig = raw_orig
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            None,
            &mut OrthoBudget::default(),
            &mut b_orig,
        )
        .expect("orig");
    let fin_flip = raw_flip
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            None,
            &mut OrthoBudget::default(),
            &mut b_flip,
        )
        .expect("flip");
    assert_eq!(fin_orig.diagonals.len(), 1);
    assert_eq!(fin_flip.diagonals.len(), 1);
    let emitted_orig = fin_orig.diagonals[0].run.faces.len();
    let emitted_flip = fin_flip.diagonals[0].run.faces.len();
    assert_ne!(
        emitted_orig, emitted_flip,
        "fixture must exercise an asymmetric collapsed diagonal tie pair (|D_L| != |D_H|)"
    );
    let used_orig = crate::mesh::MOST_DIAGONAL_FACES - b_orig.faces_left;
    let used_flip = crate::mesh::MOST_DIAGONAL_FACES - b_flip.faces_left;
    assert_eq!(
        used_orig, used_flip,
        "diagonal face budget spent must be identical under X reflection: {used_orig} vs {used_flip}"
    );
    assert!(
        used_orig > emitted_orig.min(emitted_flip),
        "budget charge must use max(|D_L|, |D_H|) rather than the smaller stored variant"
    );
    for cap in [used_orig - 1, used_orig] {
        let res_a = raw_orig
            .finalize_sections(
                "m1",
                "a",
                0,
                &mut |n| n,
                &empty_cuts,
                &empty_pins,
                &empty_faces,
                LayerSections::KeepAllDiagonals,
                None,
                &mut OrthoBudget::default(),
                &mut DiagonalBudget {
                    faces_left: cap,
                    ..DiagonalBudget::default()
                },
            )
            .is_ok();
        let res_b = raw_flip
            .finalize_sections(
                "m1",
                "a",
                0,
                &mut |n| n,
                &empty_cuts,
                &empty_pins,
                &empty_faces,
                LayerSections::KeepAllDiagonals,
                None,
                &mut OrthoBudget::default(),
                &mut DiagonalBudget {
                    faces_left: cap,
                    ..DiagonalBudget::default()
                },
            )
            .is_ok();
        assert_eq!(
            res_a, res_b,
            "cap={cap}: reflection diagonal budget mismatch"
        );
        assert_eq!(res_a, cap == used_orig);
    }

    // Retaining both variants on `poly` (`|D_L| = 3`, `|D_H| = 2`) must charge
    // combined diagonal count before combined face count so reflection never
    // flips which budget refuses (`diagonals_left = 1, faces_left = 2` refuses
    // on diagonal count in both orientations; `diagonals_left = 2, faces_left = 2`
    // refuses on combined 5 face entries in both orientations).
    for (diag_cap, face_cap, expected_substr) in [
        (
            1usize,
            2usize,
            "diagonal cross-sections (needed 2, 1 remaining)",
        ),
        (2usize, 2usize, "face entries (needed 5, 2 remaining)"),
    ] {
        let mut ba = DiagonalBudget {
            diagonals_left: diag_cap,
            faces_left: face_cap,
            ..DiagonalBudget::default()
        };
        let mut bb = DiagonalBudget {
            diagonals_left: diag_cap,
            faces_left: face_cap,
            ..DiagonalBudget::default()
        };
        let ea = match raw_orig.finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            None,
            &mut OrthoBudget::default(),
            &mut ba,
        ) {
            Err(e) => e,
            Ok(_) => panic!("poly tight budget must refuse"),
        };
        let eb = match raw_flip.finalize_sections(
            "poly",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::KeepAllDiagonals,
            None,
            &mut OrthoBudget::default(),
            &mut bb,
        ) {
            Err(e) => e,
            Ok(_) => panic!("reflected poly tight budget must refuse"),
        };
        assert_eq!(format!("{ea:?}"), format!("{eb:?}"));
        assert_eq!(ba.diagonals_left, bb.diagonals_left);
        assert_eq!(ba.faces_left, bb.faces_left);
        assert!(
            matches!(ea, Raised::Memory(ref msg) if msg.contains(expected_substr)),
            "expected {expected_substr:?}, got {ea:?}"
        );
    }
}

/// Collapsing a KCL-equivalent orthogonal tie pair `{C_L, C_H}` whose variants
/// have different face counts (`1` vs `2`) must charge `max(|C_L|, |C_H|)` so
/// X-reflection accepts and refuses identically at every `OrthoBudget::faces_left`.
#[test]
fn collapsed_ortho_tie_budget_is_reflection_invariant() {
    // Source-free tied cell `[200,400] x [200,400]` straddling critical chord
    // `x = 300`: one full-height neighbor on its left (`[0,200] x [200,400]`)
    // and two half-height neighbors on its right (`[400,550] x [200,300]` and
    // `[400,550] x [300,400]`, split by the second face box).
    let make_raw = |flip: bool| {
        let mut rects = vec![rect(0, 0, 800, 400)];
        let mut faces = vec![rect(300, 0, 310, 10), rect(400, 200, 550, 300)];
        if flip {
            for r in &mut rects {
                *r = transform_rect(Transform::FlipX, *r);
            }
            for f in &mut faces {
                *f = transform_rect(Transform::FlipX, *f);
            }
        }
        meshed_raw_for_test(
            &rects,
            MeshSize::int(200),
            3.0,
            &[],
            &faces,
            &[],
            MOST_CELLS,
            LayerSections::CurrentDensity(1.0),
            &mut DiagonalBudget::default(),
        )
        .expect("tie mesh")
    };
    let raw_orig = make_raw(false);
    let raw_flip = make_raw(true);
    let empty_cuts = std::collections::HashSet::new();
    let empty_pins = HashMap::new();
    let empty_faces = std::collections::HashSet::new();

    let mut b_orig = OrthoBudget::default();
    let mut b_flip = OrthoBudget::default();
    let fin_orig = raw_orig
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::CurrentDensity(1.0),
            None,
            &mut b_orig,
            &mut DiagonalBudget::default(),
        )
        .expect("orig");
    let fin_flip = raw_flip
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| n,
            &empty_cuts,
            &empty_pins,
            &empty_faces,
            LayerSections::CurrentDensity(1.0),
            None,
            &mut b_flip,
            &mut DiagonalBudget::default(),
        )
        .expect("flip");
    let emitted_orig: usize = fin_orig.ortho.iter().map(|s| s.run.faces.len()).sum();
    let emitted_flip: usize = fin_flip.ortho.iter().map(|s| s.run.faces.len()).sum();
    assert_ne!(
        emitted_orig, emitted_flip,
        "fixture must exercise an asymmetric collapsed tie pair (|C_L| != |C_H|)"
    );
    let used_orig = crate::mesh::MOST_SECTION_FACES - b_orig.faces_left;
    let used_flip = crate::mesh::MOST_SECTION_FACES - b_flip.faces_left;
    assert_eq!(
        used_orig, used_flip,
        "orthogonal face budget spent must be identical under X reflection: {used_orig} vs {used_flip}"
    );
    assert!(
        used_orig > emitted_orig.min(emitted_flip),
        "budget charge must use max(|C_L|, |C_H|) rather than the smaller stored variant"
    );
    for cap in [used_orig.saturating_sub(1), used_orig] {
        let res_a = raw_orig
            .finalize_sections(
                "m1",
                "a",
                0,
                &mut |n| n,
                &empty_cuts,
                &empty_pins,
                &empty_faces,
                LayerSections::CurrentDensity(1.0),
                None,
                &mut OrthoBudget {
                    steps_left: crate::mesh::MOST_ORTHO_STEPS,
                    faces_left: cap,
                },
                &mut DiagonalBudget::default(),
            )
            .is_ok();
        let res_b = raw_flip
            .finalize_sections(
                "m1",
                "a",
                0,
                &mut |n| n,
                &empty_cuts,
                &empty_pins,
                &empty_faces,
                LayerSections::CurrentDensity(1.0),
                None,
                &mut OrthoBudget {
                    steps_left: crate::mesh::MOST_ORTHO_STEPS,
                    faces_left: cap,
                },
                &mut DiagonalBudget::default(),
            )
            .is_ok();
        assert_eq!(res_a, res_b, "cap={cap}: reflection budget mismatch");
        assert_eq!(res_a, cap == used_orig);
    }
}

/// A long merged cut row exceeding `MAX_SPLIT_MEMBER_VISITS` must be declined
/// in `O(1)` by `OrthoSplitPruner` rather than scanning every cell in the row,
/// while the identical geometry with a below-cap cut row is pruned, with
/// identical decisions under X-reflection.
#[test]
fn ortho_split_pruner_caps_merged_root_member_scans() {
    let build = |bar_len: i64| -> Cell {
        let x_left = 1_100 - bar_len;
        Cell {
            shapes: vec![
                shape("m1", rect(x_left - 200, 0, 41_000, 300), "a"),
                shape("m1", rect(800, -300, 1_000, 0), "a"),
                shape("m1", rect(40_000, 300, 40_200, 600), "a"),
                shape("via1", rect(x_left, 0, 1_100, 200), "a"),
                shape("m2", rect(x_left, 0, 1_100, 200), "a"),
            ],
            pins: vec![Pin {
                net: "a".into(),
                layer: "m2".into(),
                rect: rect(x_left, 0, x_left + 200, 200),
            }],
            faces: Vec::new(),
        }
    };
    let diag_count = |cell: &Cell| -> usize {
        let rules = unit_rules(100);
        networks(cell, &rules, MeshSize::UNIT, 3.0, None)
            .expect("networks")
            .into_iter()
            .next()
            .expect("net")
            .sections
            .iter()
            .filter(|s| s.layer == "m1" && matches!(s.span, Span::Diagonal { .. }))
            .count()
    };

    // Below `MAX_SPLIT_MEMBER_VISITS` (`20 x 2 = 40` cells in the merged cut):
    // `OrthoSplitPruner` classifies the cut as Low (`has_low_ext`) and prunes
    // the `(1000, 0) -> (40000, 300)` diagonal via a clean vertical split.
    let small = build(2_000);
    assert_eq!(
        diag_count(&small),
        0,
        "below-cap merged cut must be classified and pruned by OrthoSplitPruner"
    );
    assert_eq!(
        diag_count(&transform_cell(Transform::FlipX, &small)),
        0,
        "reflected below-cap merged cut must also be pruned"
    );

    // Above `MAX_SPLIT_MEMBER_VISITS` (`2200 x 2 = 4400 > 4096` cells in the
    // merged cut): `OrthoSplitPruner` declines scanning `spec.cells` in O(1),
    // and the diagonal spans > 256 roots so `WitnessIndex` cannot substitute.
    let large = build(220_000);
    let d_orig = diag_count(&large);
    let d_flip = diag_count(&transform_cell(Transform::FlipX, &large));
    assert!(
        d_orig > 0,
        "oversized merged cut row must decline split pruning and retain the diagonal"
    );
    assert_eq!(
        d_orig, d_flip,
        "reflection must retain identical diagonal count above the member cap"
    );
}

/// The no-size-refinement path (`MeshSize::Unbounded`) must enforce `most`
/// (`max_cells`) before materializing a quadratic crossing-strip grid.
#[test]
fn no_size_crossing_strips_refuses_before_quadratic_allocation() {
    let square = [rect(0, 0, 10_000, 10_000)];
    let mut faces = Vec::with_capacity(4_000);
    for i in 0..2_000i64 {
        let lo = 4 * i + 1;
        faces.push(rect(lo, 0, lo + 1, 10_000));
        faces.push(rect(0, lo, 10_000, lo + 1));
    }
    let mut diag_budget = DiagonalBudget::default();
    let err = match crate::mesh::meshed_raw_detailed(
        &square,
        MeshSize::Unbounded,
        3.0,
        &[],
        &faces,
        &[],
        50_000,
        LayerSections::None,
        QUADTREE_COARSE_LOG2,
        None,
        false,
        &mut diag_budget,
    ) {
        Ok(_) => {
            panic!("expected cell-limit refusal on 2000x2000 crossing strips (Unbounded)")
        }
        Err(e) => e,
    };
    assert!(
        matches!(
            err,
            crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::Cells {
                most: 50_000,
                counted,
                ..
            }) if counted.exceeds_usize(50_000)
        ),
        "expected MeshMemoryError::Cells past 50_000 for Unbounded"
    );
}

/// Ordinary leaf clipping on nested source faces `[i, 4N - i] × [0, 1]` must
/// stay near-linear rather than enumerating all `N` faces per leaf, clip work
/// must respect its explicit budget, and source attachment must refuse once
/// face-cell contacts exceed its budget.
#[test]
fn nested_faces_clip_in_near_linear_work_and_attachment_respects_contact_budget() {
    let measure_clip_work = |n: i64| -> (usize, usize) {
        let wire = [rect(0, 0, 4 * n, 1)];
        let faces: Vec<Rect> = (0..n).map(|i| rect(i, 0, 4 * n - i, 1)).collect();
        let mut diag_budget = DiagonalBudget::default();
        let union = build_piece_union(&wire, &mut diag_budget).expect("union");
        let features = build_piece_features(
            &union,
            &[],
            &faces,
            &[],
            dyadic_int(1),
            QUADTREE_COARSE_LOG2,
            1,
        )
        .expect("features");
        let qt = build_quadtree(
            &union,
            &features,
            dyadic_int(1),
            3.0,
            MOST_CELLS,
            QUADTREE_COARSE_LOG2,
            None,
        )
        .expect("qt");
        let start = crate::mesh::clip::MOST_CLIP_WORK;
        let mut work_left = start;
        let clipped = crate::mesh::clip::clip_and_build_mesh_with_work(
            &qt,
            &features,
            MOST_CELLS,
            false,
            &mut work_left,
        )
        .expect("clip");
        let used = start - work_left;
        // Tight clip-work budget strictly below `used` must refuse cleanly.
        let mut tight = used / 2;
        let refused = crate::mesh::clip::clip_and_build_mesh_with_work(
            &qt, &features, MOST_CELLS, false, &mut tight,
        );
        assert!(
            matches!(
                refused,
                Err(crate::mesh::MeshError::Memory(
                    crate::mesh::MeshMemoryError::ClipWork { .. }
                ))
            ),
            "tight clip work budget must refuse cleanly"
        );
        (clipped.mesh.cells.len(), used)
    };
    let (cells_512, work_512) = measure_clip_work(512);
    let (cells_1024, work_1024) = measure_clip_work(1_024);
    assert_eq!(cells_1024, 2 * cells_512);
    assert!(cells_512 >= 2_048);
    let ratio = work_1024 as f64 / work_512.max(1) as f64;
    assert!(
        ratio < 2.5,
        "doubling nested faces must keep leaf clipping near-linear: w512={work_512}, w1024={work_1024}, ratio={ratio:.2}"
    );

    // Source attachment on `[0, 4N] × [0, 1]` with `N` distinct nested faces
    // produces Θ(N²) contacts and must refuse under a bounded contact limit.
    let n = 200i64;
    let cell = Cell {
        shapes: vec![shape("m1", rect(0, 0, 4 * n, 1), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(0, 0, 1, 1),
        }],
        faces: (0..n)
            .map(|i| Face {
                key: i + 1,
                plate: 0,
                layer: "m1".into(),
                rect: rect(i, 0, 4 * n - i, 1),
            })
            .collect(),
    };
    let rules = unit_rules(1);
    let err = crate::networks_with_face_contact_limit(&cell, &rules, MeshSize::UNIT, 3.0, 5_000)
        .expect_err("source attachment must refuse past contact limit");
    assert!(
        matches!(&err, Raised::Memory(msg) if msg.contains("source attachment")),
        "expected source attachment memory refusal, got {err:?}"
    );
    let ok = crate::networks_with_face_contact_limit(
        &cell,
        &rules,
        MeshSize::UNIT,
        3.0,
        crate::MOST_ENTRIES,
    )
    .expect("ample contact limit must succeed");
    assert_eq!(ok[0].contacts.len(), n as usize);
}

/// Reflected and rotated port queries over abutting horizontal strips of widths
/// 10, 11, and 12 (and equal-spread multi-strip sets) must consume the exact
/// same step budget and accept/refuse identically across `D_4`.
#[test]
fn reflected_and_rotated_strip_port_queries_consume_identical_budget() {
    use crate::mesh::coords::ExactCoord;
    use crate::mesh::strip_bvh::StripBvh;

    let run_x = |strips: &[Rect],
                 x_at: i128,
                 y_lo: i128,
                 y_hi: i128,
                 cap: usize|
     -> Result<usize, Raised> {
        let bvh = StripBvh::build(strips, (0, 0), true);
        let mut left = cap;
        let _ = bvh.interior_chords_in_range_x_exact_budgeted(
            ExactCoord::from_int(x_at),
            y_lo,
            y_hi,
            &mut |n| {
                if n > left {
                    left = 0;
                    Err(Raised::Memory("budget".into()))
                } else {
                    left -= n;
                    Ok(())
                }
            },
        )?;
        Ok(cap - left)
    };
    let run_y = |strips: &[Rect],
                 y_at: i128,
                 x_lo: i128,
                 x_hi: i128,
                 cap: usize|
     -> Result<usize, Raised> {
        let bvh = StripBvh::build(strips, (0, 0), false);
        let mut left = cap;
        let _ = bvh.interior_chords_in_range_y_exact_budgeted(
            ExactCoord::from_int(y_at),
            x_lo,
            x_hi,
            &mut |n| {
                if n > left {
                    left = 0;
                    Err(Raised::Memory("budget".into()))
                } else {
                    left -= n;
                    Ok(())
                }
            },
        )?;
        Ok(cap - left)
    };

    let orig = [rect(0, 0, 10, 10), rect(0, 10, 11, 20), rect(0, 20, 12, 30)];
    let flip_y = [rect(0, 0, 12, 10), rect(0, 10, 11, 20), rect(0, 20, 10, 30)];
    let flip_x = [rect(2, 0, 12, 10), rect(1, 10, 12, 20), rect(0, 20, 12, 30)];
    let rot90 = [rect(0, 0, 10, 10), rect(10, 0, 20, 11), rect(20, 0, 30, 12)];

    let s_orig = run_x(&orig, 1, 0, 9, 1_000).expect("orig");
    let s_fy = run_x(&flip_y, 1, 21, 30, 1_000).expect("flip_y");
    let s_fx = run_x(&flip_x, 11, 0, 9, 1_000).expect("flip_x");
    let s_rot = run_y(&rot90, 1, 0, 9, 1_000).expect("rot90");
    assert_eq!(
        s_orig, s_fy,
        "Y-reflection must consume identical port query steps"
    );
    assert_eq!(
        s_orig, s_fx,
        "X-reflection must consume identical port query steps"
    );
    assert_eq!(
        s_orig, s_rot,
        "90-degree rotation must consume identical port query steps"
    );

    // Exact boundary: `s_orig` accepts all 4 orientations; `s_orig - 1` refuses all 4.
    assert!(run_x(&orig, 1, 0, 9, s_orig).is_ok());
    assert!(run_x(&flip_y, 1, 21, 30, s_orig).is_ok());
    assert!(run_x(&flip_x, 11, 0, 9, s_orig).is_ok());
    assert!(run_y(&rot90, 1, 0, 9, s_orig).is_ok());
    assert!(run_x(&orig, 1, 0, 9, s_orig - 1).is_err());
    assert!(run_x(&flip_y, 1, 21, 30, s_orig - 1).is_err());
    assert!(run_x(&flip_x, 11, 0, 9, s_orig - 1).is_err());
    assert!(run_y(&rot90, 1, 0, 9, s_orig - 1).is_err());

    // Equal centroid spread (`sx == sy > 0`) under 90-degree rotation & reflection.
    let diag_orig = [
        rect(0, 0, 10, 10),
        rect(10, 10, 20, 20),
        rect(20, 20, 30, 30),
        rect(0, 20, 10, 30),
        rect(20, 0, 30, 10),
    ];
    let diag_rot: Vec<Rect> = diag_orig
        .iter()
        .map(|r| rect(r.y0, 30 - r.x1, r.y1, 30 - r.x0))
        .collect();
    let d_orig = run_x(&diag_orig, 5, 0, 9, 1_000).expect("diag orig");
    let d_rot = run_y(&diag_rot, 25, 0, 9, 1_000).expect("diag rot");
    assert_eq!(
        d_orig, d_rot,
        "equal-spread sx==sy tree must be 90-degree rotation invariant"
    );
}

/// On a `[0, 2^52] × [0, 2]` bar split at `x = 1` and `x = 2` (where piece-wide
/// `at_tol = 4 nm` exceeds the 1 nm cell width), the zero-flux Neumann stencil
/// at exterior boundary `x = 0` (and its X-reflection `x = 2^52`) must sample
/// strictly the boundary-incident cell, and never bleed across empty space.
#[test]
fn poly_boundary_stencil_selects_incident_cell_under_reflection_on_long_bar() {
    let w: i64 = 1i64 << 52;
    let bar = [rect(0, 0, w, 2)];

    let sample_exterior = |faces: &[Rect], at_local: i128, expect_box: [f64; 4]| {
        let mut diag_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &bar,
            MeshSize::Unbounded,
            f64::INFINITY,
            &[],
            faces,
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut diag_budget,
        )
        .expect("long bar mesh");
        assert_eq!(raw.mesh.cells.len(), 3, "expected 3 split cells");
        let graph = RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| n,
            &std::collections::HashSet::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );
        let mut acc = BTreeMap::new();
        let covered = crate::mesh::ortho::sample_line_weights(
            &raw.mesh,
            &raw.face_geom,
            &graph,
            Axis::X,
            at_local,
            0,
            2,
            &mut acc,
            &mut |_| Ok(()),
        )
        .expect("sample");
        let weights = crate::mesh::ortho::normalize_weight_map(acc, covered);
        assert_eq!(
            weights.len(),
            1,
            "exterior Neumann stencil must sample exactly one incident cell: {weights:?}"
        );
        let (cell_id, weight) = weights[0];
        assert!((weight - 1.0).abs() < 1e-12);
        assert_eq!(
            raw.mesh.cells[cell_id as usize], expect_box,
            "sampled non-incident cell instead of {expect_box:?}"
        );
    };

    // Original: cells `[0, 1]`, `[1, 2]`, `[2, 2^52]`; exterior sample at `x = 0`.
    sample_exterior(
        &[rect(0, 0, 1, 2), rect(1, 0, 2, 2)],
        0,
        [0.0, 0.0, 1.0, 2.0],
    );
    // Reflected in X: cells `[0, 2^52 - 2]`, `[2^52 - 2, 2^52 - 1]`, `[2^52 - 1, 2^52]`;
    // exterior sample at `x = 2^52`.
    sample_exterior(
        &[rect(w - 2, 0, w - 1, 2), rect(w - 1, 0, w, 2)],
        i128::from(w),
        [(w - 1) as f64, 0.0, w as f64, 2.0],
    );

    // U-shaped bar `[0, 1] × [0, 2] ∪ [2, 2^52] × [0, 2]` joined at `y ∈ [2, 4]`:
    // empty space `[1, 2] × [0, 2]` is narrower than `at_tol = 4 nm`. Sampling
    // the exterior boundary `x = 2` over `y ∈ [0, 2]` must still sample only `[2, 3]`
    // with zero interpolation across empty space from `[0, 1]`.
    let u_shapes = [rect(0, 0, 1, 2), rect(2, 0, w, 2), rect(0, 2, w, 4)];
    let u_faces = [rect(2, 0, 3, 2)];
    let mut diag_budget_u = DiagonalBudget::default();
    let raw_u = meshed_raw_for_test(
        &u_shapes,
        MeshSize::Unbounded,
        f64::INFINITY,
        &[],
        &u_faces,
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut diag_budget_u,
    )
    .expect("U bar mesh");
    let graph_u = RootGraph::build(
        &raw_u.mesh,
        0,
        &mut |n| n,
        &std::collections::HashSet::new(),
        &HashMap::new(),
        &std::collections::HashSet::new(),
    );
    let mut acc_u = BTreeMap::new();
    let cov_u = crate::mesh::ortho::sample_line_weights(
        &raw_u.mesh,
        &raw_u.face_geom,
        &graph_u,
        Axis::X,
        2,
        0,
        2,
        &mut acc_u,
        &mut |_| Ok(()),
    )
    .expect("sample U");
    let w_u = crate::mesh::ortho::normalize_weight_map(acc_u, cov_u);
    assert_eq!(
        w_u.len(),
        1,
        "must not interpolate across empty gap: {w_u:?}"
    );
    let sampled_box = raw_u.mesh.cells[w_u[0].0 as usize];
    assert_eq!(sampled_box, [2.0, 0.0, 3.0, 2.0]);
}

/// `OrthoSplitPruner` must range-filter strip queries to each diagonal's window
/// rather than scanning and caching entire comb lines outside the diagonal box.
#[test]
fn ortho_split_pruner_ignores_distant_comb_fingers_and_caps_probe_visits() {
    let measure_pruner_steps = |distant_fingers: i64| -> (bool, usize) {
        // Horizontal bus `[0, 60] × [10, 20]` (10 nm high) with opposite 2 nm
        // stubs at `x ∈ [10, 12]` and `x ∈ [50, 52]`: diagonal `(10, 10) -> (52, 20)`
        // has length `sqrt(1864) ≈ 43.17 nm` while a vertical split at `x = 30`
        // plus both stubs costs `10 + 2 + 2 = 14 nm`. Add `distant_fingers` comb
        // teeth at `y >= 1000` crossed by the same vertical split lines.
        let mut rects = vec![
            rect(0, 10, 60, 20),
            rect(10, 0, 12, 10),
            rect(50, 20, 52, 30),
            rect(0, 10, 5, 1_000 + 20 * distant_fingers),
        ];
        for k in 0..distant_fingers {
            let y0 = 1_000 + 20 * k;
            rects.push(rect(0, y0, 60, y0 + 10));
        }
        let mut diag_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &rects,
            MeshSize::Unbounded,
            f64::INFINITY,
            &[],
            &[rect(28, 10, 32, 20)],
            &[],
            MOST_CELLS,
            LayerSections::CurrentDensity(1.0),
            &mut diag_budget,
        )
        .expect("comb mesh");
        let graph = RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| n,
            &std::collections::HashSet::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );
        let mut ortho_budget = OrthoBudget::default();
        let extracted = crate::mesh::ortho::extract_ortho_sections(
            &raw.mesh,
            &raw.face_geom,
            &raw.x_line_faces,
            &raw.y_line_faces,
            &graph,
            &[],
            &raw.features,
            &raw.odd_pin_x_flanks,
            &raw.odd_pin_y_flanks,
            raw.diagonals.len(),
            None,
            &mut ortho_budget,
        )
        .expect("extract ortho");
        let diag = raw
            .diagonals
            .iter()
            .copied()
            .find(|d| d.x0 == 10 && d.x1 == 52 && d.y0 == 10 && d.y1 == 20)
            .expect("local bus-stub diagonal");
        let mut pruner = crate::mesh::ortho_split::OrthoSplitPruner::build(
            &raw.mesh,
            &raw.features,
            &graph,
            &[],
            &extracted.full_clean_x,
            &extracted.full_clean_y,
            raw.diagonals.len(),
        )
        .expect("split pruner");
        let b_rect = rect(diag.x0, diag.y0.min(diag.y1), diag.x1, diag.y0.max(diag.y1));
        let span = Span::Diagonal {
            x0: diag.x0,
            y0: diag.y0,
            x1: diag.x1,
            y1: diag.y1,
        };
        let line = crate::mesh::coords::LocalDiagLine::new(
            &raw.mesh.space,
            diag.x0,
            diag.y0,
            diag.x1,
            diag.y1,
            diag.rising,
        );
        let pruned = pruner.prunes(&diag, &b_rect, &line, span.length(), 1.0);
        (pruned, pruner.total_probe_steps())
    };
    let (pruned_100, steps_100) = measure_pruner_steps(100);
    let (pruned_800, steps_800) = measure_pruner_steps(800);
    assert!(
        pruned_100 && pruned_800,
        "local diagonal must prune cleanly"
    );
    let ratio = steps_800 as f64 / steps_100.max(1) as f64;
    assert!(
        ratio < 2.0,
        "8x more distant comb fingers must scale sublinearly in probe steps: s100={steps_100}, s800={steps_800}, ratio={ratio:.2}"
    );
}

/// A 5 nm chord over `[1, 6]` translated transversely by `2^53 nm` must keep
/// its exact `5 nm` width in `Span::Axis::length()` and `Units::of`, so its
/// EM ratio (`~1.10 > 1.0`) and over-limit verdict remain translation-invariant.
#[test]
fn translated_axis_span_preserves_em_density_and_verdict_past_2_to_53() {
    let tech = gf180_tech();
    let run_at = |t: i64| -> electromigration_report_rust_proto::ledare::LayerCurrent {
        let cell = Cell {
            shapes: vec![shape("m1", rect(0, t + 1, 30, t + 6), "a")],
            pins: vec![Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: rect(14, t + 1, 30, t + 6),
            }],
            faces: vec![Face {
                key: 1,
                plate: 0,
                layer: "m1".into(),
                rect: rect(0, t + 1, 2, t + 6),
            }],
        };
        // GF180MCU `m1` DC limit at 125 C is 0.67 mA/um; at 5 nm (0.005 um),
        // 3.685 uA gives 0.737 mA/um (ratio 1.10 > 1.0), whereas a rounded
        // 6 nm width would drop to 0.614 mA/um (ratio 0.917 < 1.0) and flip.
        let rules = rules_of(&tech, &cell);
        let dc = Entering {
            state: "on".into(),
            condition: String::new(),
            times: None,
            amperes: vec![(1, vec![3.685e-6])],
            gross: HashMap::from([(1, vec![3.685e-6])]),
            left_out: HashMap::new(),
        };
        let (nets, problems) = measure_entering(
            &cell,
            &[],
            &rules,
            &tech,
            125.0,
            &[dc],
            MeshSize::Unbounded,
            f64::INFINITY,
        )
        .expect("measure_entering");
        assert!(problems.is_empty(), "{problems:?}");
        nets.iter()
            .find(|n| n.net == "a")
            .expect("net a")
            .layers
            .iter()
            .find(|l| l.layer == "m1")
            .expect("layer m1")
            .clone()
    };
    let base = run_at(0);
    let shifted = run_at(1i64 << 53);
    let bw = base.worst.as_option().expect("base worst");
    let sw = shifted.worst.as_option().expect("shifted worst");
    assert!(
        (sw.width_um - 0.005).abs() < 1e-12,
        "expected exact 5 nm width (0.005 um), got {}",
        sw.width_um
    );
    assert!(
        (sw.width_um - bw.width_um).abs() < 1e-12,
        "width drifted under 2^53 translation: base={}, shifted={}",
        bw.width_um,
        sw.width_um
    );
    assert!(
        (sw.value_ma - bw.value_ma).abs() <= 1e-9,
        "density drifted under 2^53 translation: base={}, shifted={}",
        bw.value_ma,
        sw.value_ma
    );
    assert!(
        (sw.ratio - bw.ratio).abs() <= 1e-9 && sw.ratio > 1.05,
        "ratio drifted or flipped under 2^53 translation: base={}, shifted={}",
        bw.ratio,
        sw.ratio
    );
    assert!(
        !base.over.is_empty() && !shifted.over.is_empty(),
        "EM over-limit verdict must not flip under 2^53 translation"
    );
}

/// Standalone `Mesh::at` must find every cell whose reported world `f64` box
/// contains `(x, y)` even when `origin` and cell edges round at `T = 2^53`.
#[test]
fn standalone_mesh_at_finds_both_cells_on_reported_edge_past_2_to_53() {
    let t: i64 = 1i64 << 53;
    let mesh = meshed(
        &[rect(t + 1, 0, t + 8, 1)],
        MeshSize::Unbounded,
        2.0,
        &[],
        MOST_CELLS,
    )
    .expect("mesh past 2^53");
    assert_eq!(mesh.cells.len(), 4);
    for dx in [0i64, 2, 4, 6, 8] {
        let qx = (t + dx) as f64;
        let expected: Vec<usize> = mesh
            .cells
            .iter()
            .enumerate()
            .filter_map(|(k, &[x0, y0, x1, y1])| {
                (x0 <= qx && qx <= x1 && y0 <= 0.5 && 0.5 <= y1).then_some(k)
            })
            .collect();
        let got = mesh.at(qx, 0.5);
        assert_eq!(
            got, expected,
            "Mesh::at(T+{dx}, 0.5) missed reported closed-box cell(s): cells={:?}",
            mesh.cells
        );
    }
    assert_eq!(
        mesh.at((t + 4) as f64, 0.5).len(),
        2,
        "interior reported edge T+4 must return both incident cells"
    );
}

/// On a comb with `N` fingers and `N` transverse feature breakpoints, every
/// single strip in both `H_strips` and `V_strips` stays strictly below `most`,
/// yet cumulative occupied cells are `Theta(N^2)`. Incremental cell-cap
/// enforcement must refuse on the exact cumulative cell exceeding `most`
/// without accumulating quadratic runs or spending quadratic work.
#[test]
fn no_size_comb_refuses_incrementally_at_caller_cell_cap() {
    let n: i64 = 200;
    let most = 1_500usize;
    let mut rects = vec![rect(0, 0, 10, 20 * n)];
    for k in 0..n {
        let y0 = 20 * k;
        rects.push(rect(0, y0, 20 * n + 100, y0 + 10));
    }
    let mut faces = Vec::with_capacity(n as usize);
    for k in 0..n {
        let x0 = 50 + 20 * k;
        faces.push(rect(x0, 0, x0 + 10, 20 * n));
    }
    let mut diag_budget = DiagonalBudget::default();
    let union = build_piece_union(&rects, &mut diag_budget).expect("union");
    let features =
        build_piece_features(&union, &[], &faces, &[], None, 3, rects.len()).expect("features");
    // Verify that every individual strip in BOTH `h_bvh` and `v_bvh` has
    // strictly fewer grid cells than `most`, so only the cumulative union cap
    // can trigger refusal.
    let nx_est = (2 * n + 2) as usize;
    let ny_est = (2 * n) as usize;
    let max_single_strip_cells = nx_est.max(ny_est);
    assert!(
        max_single_strip_cells < most,
        "every single 1-row/1-col strip ({max_single_strip_cells}) must fit strictly below most={most}"
    );
    let space = crate::mesh::coords::CoordSpace::new_exact(union.bound, 2);
    let mut work_left = super::MOST_QUADTREE_NODES;
    let err = crate::mesh::clip::initial_no_size_subrects(&space, &features, most, &mut work_left)
        .expect_err("comb must fail caller cell cap before quadratic run accumulation");
    let spent = super::MOST_QUADTREE_NODES - work_left;
    match err {
        crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::Cells {
            most: m,
            counted,
            ..
        }) => {
            assert_eq!(m, most);
            assert!(
                counted.exceeds_usize(most)
                    && !counted.exceeds_usize(most + max_single_strip_cells),
                "expected incremental cumulative cell-cap trip in ({most}, {}], got {counted:?}",
                most + max_single_strip_cells
            );
        }
        _ => panic!("expected Cells cap error"),
    }
    assert!(
        spent < 40_000,
        "comb cell-cap refusal spent {spent} work (expected sub-quadratic near-linear refusal)"
    );
}

/// Top-down refinement over `N` nested faces covering the middle of a long bar
/// (including common-bottom faces whose staggered tops exceed their X spread)
/// must query `O(log^2 N)` per interior node rather than scanning all `N`
/// nested faces, and pin-face isolation must meter its strip-BVH checks.
#[test]
fn nested_faces_top_down_refinement_is_polylog_and_pin_isolation_meters_strips() {
    let measure_interior_visits = |n: i64| -> usize {
        let bar_w = 40_000i64;
        let bar_h = 40_000i64 + 100 * n;
        let bar = [rect(0, 0, bar_w, bar_h)];
        let mut faces = Vec::with_capacity(n as usize + 2);
        // Common bottom `y0 = 0`, staggered tops exceeding X spread so naive
        // centroid-spread BVHs split on Y and pair left/right vertical edges.
        for k in 0..n {
            faces.push(rect(100 + k * 2, 0, bar_w - 100 - k * 2, 2_000 + 100 * k));
        }
        // Also add small off-center faces to defeat naive root-only intersection.
        faces.push(rect(0, 0, 40, 40));
        faces.push(rect(bar_w - 40, 0, bar_w, 40));
        let mut diag_budget = DiagonalBudget::default();
        let union = build_piece_union(&bar, &mut diag_budget).expect("union");
        let features = build_piece_features(&union, &[], &faces, &[], dyadic_int(50), 3, bar.len())
            .expect("features");
        let sh = 2u32;
        let mut total_visits = 0usize;
        for step in 0..32i128 {
            let x0 = (16_000 + step * 200) << sh;
            let x1 = x0 + (200 << sh);
            let (hit, v) =
                features
                    .v_face_edges
                    .any_vertical_in_scaled_visits(x0, 0, x1, 2_000 << sh, 2, sh);
            assert!(
                !hit,
                "interior middle node has no face boundaries inside it"
            );
            total_visits += v;
        }
        total_visits
    };
    let v256 = measure_interior_visits(256);
    let v1024 = measure_interior_visits(1024);
    assert!(
        v1024 <= v256.saturating_mul(2) + 32 && v1024 <= 128,
        "staggered-top interior face-edge queries grew faster than O(log N): v256={v256}, v1024={v1024}"
    );

    // Pin-face isolation must charge `h_bvh` overlap checks to `work_left`:
    // build a comb with many horizontal strips, a pin on the spine, and a face
    // overlapping the pin leaf, then exhaust `work_left` strictly below the
    // required `h_bvh` + face visits and confirm clean refusal.
    let mut comb = vec![rect(0, 0, 200, 4_000)];
    for k in 0..200i64 {
        comb.push(rect(0, k * 20, 400, k * 20 + 10));
    }
    let mut diag_budget = DiagonalBudget::default();
    let union = build_piece_union(&comb, &mut diag_budget).expect("union");
    let pin = (20i128, 20i128);
    let face = rect(0, 0, 20, 20);
    let features =
        build_piece_features(&union, &[], &[face], &[pin], dyadic_int(100), 3, comb.len())
            .expect("features");
    let mut full_work = super::MOST_QUADTREE_NODES;
    super::build_quadtree_with_isolation_work(
        &union,
        &features,
        dyadic_int(100),
        3.0,
        MOST_CELLS,
        3,
        None,
        &mut full_work,
    )
    .expect("unbounded isolation succeeds");
    let needed = super::MOST_QUADTREE_NODES - full_work;
    assert!(needed > 1, "expected nonzero metered isolation work");
    let mut tight = 1usize;
    let err = super::build_quadtree_with_isolation_work(
        &union,
        &features,
        dyadic_int(100),
        3.0,
        MOST_CELLS,
        3,
        None,
        &mut tight,
    );
    assert!(
        matches!(
            err,
            Err(crate::mesh::MeshError::Memory(
                crate::mesh::MeshMemoryError::RefinementWork { .. }
            ))
        ),
        "tight isolation work cap must fail cleanly"
    );
}

/// `Builder::faces` must look up meshes via a budgeted `RectBvh` rather than
/// scanning `Index::near` buckets across broad faces.
#[test]
fn broad_faces_source_attachment_avoids_bucket_scan_and_meters_mesh_bvh() {
    let rules = unit_rules(100);
    // Single 1 mm × 100 µm plate (~25,000 `2000 nm` buckets) with 250 broad faces.
    let plate = rect(0, 0, 1_000_000, 100_000);
    let mut faces = Vec::with_capacity(250);
    for k in 0..250usize {
        let inset = (k as i64) * 100;
        faces.push(crate::Face {
            key: (k + 1) as i64,
            plate: 0,
            layer: "m1".into(),
            rect: rect(inset, 0, 1_000_000 - inset, 100_000),
        });
    }
    let cell = Cell {
        shapes: vec![shape("m1", plate, "n")],
        pins: vec![Pin {
            net: "n".into(),
            layer: "m1".into(),
            rect: rect(0, 0, 2_000, 2_000),
        }],
        faces,
    };
    // With `face_contact_limit = 50`, `RectBvh` refuses in `O(limit)` visits
    // before collecting all 250 broad faces.
    let err =
        crate::networks_with_face_contact_limit(&cell, &rules, MeshSize::Unbounded, 100.0, 50);
    assert!(
        matches!(err, Err(Raised::Memory(ref msg)) if msg.contains("source attachment")),
        "expected source attachment budget refusal"
    );
}

/// `emit_inter_subrect_faces_axis` must sweep hanging-node interfaces in a
/// single linear pass (`O(N)` faces in `O(N)` steps) rather than restarting the
/// inner cell sweep quadratically.
#[test]
fn inter_subrect_face_emission_is_linear_on_hanging_interface() {
    let build_interface = |n: i64| -> usize {
        let rects = [rect(0, 0, 10, 20 * n), rect(10, 0, 20, 20 * n)];
        let mut faces = Vec::with_capacity(n as usize);
        for k in 0..n {
            faces.push(rect(10, 20 * k, 20, 20 * k + 10));
        }
        let mut diag_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &rects,
            MeshSize::Unbounded,
            2.0,
            &[],
            &faces,
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut diag_budget,
        )
        .expect("hanging interface mesh");
        raw.x_line_faces.values().map(Vec::len).sum::<usize>()
    };
    let f64_n = build_interface(64);
    let f256_n = build_interface(256);
    assert!(f64_n >= 64 && f256_n >= 256);
    assert!(
        f256_n <= f64_n * 5,
        "inter-subrect faces should scale linearly: f64={f64_n}, f256={f256_n}"
    );
}

/// Clipping work must be identical for a single rectangle with `N` vertical vs
/// `N` horizontal intervals, and `LocalDiagLine::box_may_cross` must agree
/// bit-for-bit under X/Y reflection and 90° rotation even at `W = 2^54`.
#[test]
fn d4_symmetric_clip_work_and_local_diag_line_predicate_at_2_to_54() {
    let n = 64i64;
    let bar_h = [rect(0, 0, 10 * n, 10)];
    let faces_h: Vec<Rect> = (1..n).map(|k| rect(10 * k, 0, 10 * k + 5, 10)).collect();
    let bar_v = [rect(0, 0, 10, 10 * n)];
    let faces_v: Vec<Rect> = (1..n).map(|k| rect(0, 10 * k, 10, 10 * k + 5)).collect();

    let clip_cost = |rects: &[Rect], faces: &[Rect]| -> usize {
        let mut diag_budget = DiagonalBudget::default();
        let union = build_piece_union(rects, &mut diag_budget).expect("union");
        let features =
            build_piece_features(&union, &[], faces, &[], None, 3, rects.len()).expect("features");
        let space = crate::mesh::coords::CoordSpace::new_exact(union.bound, 2);
        let mut work = super::MOST_QUADTREE_NODES;
        let subs =
            crate::mesh::clip::initial_no_size_subrects(&space, &features, MOST_CELLS, &mut work)
                .expect("clip");
        assert_eq!(subs.len(), (2 * n - 1) as usize);
        super::MOST_QUADTREE_NODES - work
    };
    let cost_h = clip_cost(&bar_h, &faces_h);
    let cost_v = clip_cost(&bar_v, &faces_v);
    assert_eq!(
        cost_h, cost_v,
        "90-degree rotated single-rectangle clipping must consume identical work: h={cost_h}, v={cost_v}"
    );

    // Exact `W = 2^54` reflection test for `LocalDiagLine::box_may_cross`.
    let w: i64 = 1i64 << 54;
    let bound = rect(0, 0, w, w);
    let space = crate::mesh::coords::CoordSpace::new_exact(bound, 2);
    let line_orig = crate::mesh::coords::LocalDiagLine::new(&space, 2, 2, w - 2, w - 2, true);
    let bx = [
        space.world_int_to_centered_f64(w - 3, true),
        space.world_int_to_centered_f64(w - 72_057_598, false),
        space.world_int_to_centered_f64(w - 2, true),
        space.world_int_to_centered_f64(w - 72_057_597, false),
    ];
    let hit_orig = line_orig.box_may_cross(&bx);

    // Flip X: `x -> w - x`, rising becomes falling, `bx -> [-bx[2], bx[1], -bx[0], bx[3]]`.
    let line_fx = crate::mesh::coords::LocalDiagLine::new(&space, 2, w - 2, w - 2, 2, false);
    let bx_fx = [-bx[2], bx[1], -bx[0], bx[3]];
    assert_eq!(
        line_fx.box_may_cross(&bx_fx),
        hit_orig,
        "LocalDiagLine::box_may_cross changed under X reflection at W=2^54"
    );

    // Flip Y: `y -> w - y`, rising becomes falling, `bx -> [bx[0], -bx[3], bx[2], -bx[1]]`.
    let bx_fy = [bx[0], -bx[3], bx[2], -bx[1]];
    assert_eq!(
        line_fx.box_may_cross(&bx_fy),
        hit_orig,
        "LocalDiagLine::box_may_cross changed under Y reflection at W=2^54"
    );

    // Rot90: `(x, y) -> (w - y, x)`, rising becomes falling, `bx -> [-bx[3], bx[0], -bx[1], bx[2]]`.
    let bx_rot = [-bx[3], bx[0], -bx[1], bx[2]];
    assert_eq!(
        line_fx.box_may_cross(&bx_rot),
        hit_orig,
        "LocalDiagLine::box_may_cross changed under 90-degree rotation at W=2^54"
    );
}

/// `poly` sampling must preserve real 1 nm intervals on a `2^52 nm` bar under
/// reflection, and a strict cell spanning `K` hanging neighbors must sweep its
/// neighbor faces in `O(K log K)` rather than rescanning all `K` faces per
/// interval.
#[test]
fn poly_stencil_preserves_1nm_interval_on_2_to_52_bar_and_avoids_quadratic_neighbor_rescan() {
    // 1. Real 1 nm interval `[10, 11]` along Y on a `2 × 2^52` vertical bar.
    let h: i64 = 1i64 << 52;
    let sample_1nm = |y_face_lo: i64, y_face_hi: i64| -> Vec<(f64, f64)> {
        let bar = [rect(0, 0, 2, h)];
        let faces = [rect(0, y_face_lo, 2, y_face_hi)];
        let mut diag_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &bar,
            MeshSize::Unbounded,
            f64::INFINITY,
            &[],
            &faces,
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut diag_budget,
        )
        .expect("long vertical bar");
        let graph = RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| n,
            &std::collections::HashSet::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );
        let mut acc = BTreeMap::new();
        let cov = crate::mesh::ortho::sample_line_weights(
            &raw.mesh,
            &raw.face_geom,
            &graph,
            Axis::X,
            1,
            0,
            i128::from(h),
            &mut acc,
            &mut |_| Ok(()),
        )
        .expect("sample 1nm");
        assert!((cov - h as f64).abs() <= 1e-6);
        let mut cell_weights: Vec<(f64, f64)> = acc
            .into_iter()
            .map(|(cid, w)| {
                let c = raw.mesh.cells[cid as usize];
                (c[3] - c[1], w)
            })
            .collect();
        cell_weights.sort_by(|a, b| a.0.total_cmp(&b.0));
        cell_weights
    };
    let orig = sample_1nm(10, 11);
    let refl = sample_1nm(h - 11, h - 10);
    assert_eq!(
        orig.len(),
        3,
        "must preserve all 3 cells including 1 nm interval: {orig:?}"
    );
    assert_eq!(
        refl.len(),
        3,
        "reflected must also preserve 1 nm interval: {refl:?}"
    );
    assert!(
        (orig[0].0 - 1.0).abs() < 1e-9 && (orig[0].1 - 1.0).abs() < 1e-9,
        "1 nm cell must get exact weight 1.0: {orig:?}"
    );
    for (a, b) in orig.iter().zip(refl.iter()) {
        assert!(
            (a.0 - b.0).abs() <= 1e-9 && (a.1 - b.1).abs() <= 1e-6,
            "{orig:?} vs {refl:?}"
        );
    }

    // 2. Tall strict cell bordering `K` hanging neighbor faces: step count
    //    must scale near-linearly (`O(K log K)`), not quadratically.
    let measure_strict_steps = |k: i64| -> usize {
        let rects = [rect(0, 0, 200, 10 * k), rect(200, 0, 210, 10 * k)];
        let mut faces = Vec::with_capacity(k as usize);
        for i in 0..k {
            faces.push(rect(200, 10 * i, 210, 10 * i + 5));
        }
        let mut diag_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &rects,
            MeshSize::Unbounded,
            f64::INFINITY,
            &[],
            &faces,
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut diag_budget,
        )
        .expect("hanging neighbor mesh");
        let graph = RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| n,
            &std::collections::HashSet::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );
        let mut steps = 0usize;
        let mut acc = BTreeMap::new();
        let cov = crate::mesh::ortho::sample_line_weights(
            &raw.mesh,
            &raw.face_geom,
            &graph,
            Axis::X,
            150,
            0,
            i128::from(10 * k),
            &mut acc,
            &mut |n| {
                steps += n;
                Ok(())
            },
        )
        .expect("sample hanging");
        assert!((cov - (10 * k) as f64).abs() <= 1e-6);
        steps
    };
    let s64 = measure_strict_steps(64);
    let s256 = measure_strict_steps(256);
    assert!(
        s256 <= s64.saturating_mul(6),
        "strict cell neighbor sampling grew faster than O(K log K): s64={s64}, s256={s256}"
    );
}

/// `OrthoSplitPruner`'s corner check must cap BVH candidate visits and spilling
/// corner cell face scans at `MAX_SPLIT_PROBE_VISITS` rather than scanning
/// arbitrarily many hanging neighbors outside all pruning budgets.
#[test]
fn ortho_split_pruner_caps_corner_check_neighbor_scans() {
    let n_hang = 5_000i64;
    let rects = [
        rect(0, 10, 60, 20),
        rect(10, 0, 12, 10),
        rect(50, 20, 52, 30),
        rect(0, 10 - n_hang, 10, 20),
        rect(-10, 10 - n_hang, 0, 20),
    ];
    let mut faces = vec![rect(28, 10, 32, 20)];
    for k in 0..n_hang {
        faces.push(rect(-10, 10 - n_hang + k, 0, 10 - n_hang + k + 1));
    }
    let mut diag_budget = DiagonalBudget::default();
    let raw = meshed_raw_for_test(
        &rects,
        MeshSize::Unbounded,
        f64::INFINITY,
        &[],
        &faces,
        &[],
        MOST_CELLS,
        LayerSections::CurrentDensity(1.0),
        &mut diag_budget,
    )
    .expect("spilling corner mesh");
    let graph = RootGraph::build(
        &raw.mesh,
        0,
        &mut |n| n,
        &std::collections::HashSet::new(),
        &HashMap::new(),
        &std::collections::HashSet::new(),
    );
    let mut ortho_budget = OrthoBudget::default();
    let ortho = crate::mesh::ortho::extract_ortho_sections(
        &raw.mesh,
        &raw.face_geom,
        &raw.x_line_faces,
        &raw.y_line_faces,
        &graph,
        &[],
        &raw.features,
        &raw.odd_pin_x_flanks,
        &raw.odd_pin_y_flanks,
        1,
        None,
        &mut ortho_budget,
    )
    .expect("ortho");
    let mut pruner = crate::mesh::ortho_split::OrthoSplitPruner::build(
        &raw.mesh,
        &raw.features,
        &graph,
        &[],
        &ortho.full_clean_x,
        &ortho.full_clean_y,
        1,
    )
    .expect("pruner");
    let diag = crate::mesh::discovery::DiagonalCut {
        x0: 10,
        y0: 10,
        x1: 52,
        y1: 20,
        rising: true,
    };
    let b_rect = rect(10, 10, 52, 20);
    let line = crate::mesh::coords::LocalDiagLine::new(&raw.mesh.space, 10, 10, 52, 20, true);
    let diag_len = (42.0_f64).hypot(10.0).max(1.0);
    let _ = pruner.prunes(&diag, &b_rect, &line, diag_len, 1.0);
    assert!(
        pruner.total_probe_steps() <= 12_288,
        "corner check + split probes exceeded bounded cap: {}",
        pruner.total_probe_steps()
    );
}

/// On a `2^54 nm` vertical bar, centered `[10, 11]` has adjacent `f64`
/// endpoints whose midpoint collapses to one endpoint. Interval-bound cell
/// activation must preserve the exact 1 nm cell weight in both original and
/// reflected orientations.
#[test]
fn poly_sampling_preserves_adjacent_f64_1nm_interval_on_2_to_54_bar() {
    let h: i64 = 1i64 << 54;
    let sample_1nm = |y_face_lo: i64, y_face_hi: i64| -> Vec<(f64, f64)> {
        let bar = [rect(0, 0, 2, h)];
        let faces = [rect(0, y_face_lo, 2, y_face_hi)];
        let mut diag_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &bar,
            MeshSize::Unbounded,
            f64::INFINITY,
            &[],
            &faces,
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut diag_budget,
        )
        .expect("2^54 vertical bar");
        let graph = RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| n,
            &std::collections::HashSet::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );
        let mut acc = BTreeMap::new();
        let cov = crate::mesh::ortho::sample_line_weights(
            &raw.mesh,
            &raw.face_geom,
            &graph,
            Axis::X,
            1,
            0,
            i128::from(h),
            &mut acc,
            &mut |_| Ok(()),
        )
        .expect("sample 1nm at 2^54");
        assert!((cov - h as f64).abs() <= 1e-6);
        let mut cell_weights: Vec<(f64, f64)> = acc
            .into_iter()
            .map(|(cid, w)| {
                let c = raw.mesh.cells[cid as usize];
                (c[3] - c[1], w)
            })
            .collect();
        cell_weights.sort_by(|a, b| a.0.total_cmp(&b.0));
        cell_weights
    };
    let orig = sample_1nm(10, 11);
    let refl = sample_1nm(h - 11, h - 10);
    assert_eq!(
        orig.len(),
        3,
        "adjacent-f64 1 nm interval dropped: {orig:?}"
    );
    assert_eq!(
        refl.len(),
        3,
        "reflected adjacent-f64 1 nm interval dropped: {refl:?}"
    );
    assert!(
        (orig[0].1 - 1.0).abs() < 1e-9 && (refl[0].1 - 1.0).abs() < 1e-9,
        "1 nm cell at 2^54 must get exact weight 1.0: orig={orig:?}, refl={refl:?}"
    );
}

/// Equal-global-strip-count L-shape leaf clipping, level-by-level BFS strip
/// overlap metering, and per-layer `WorldRectBvh` source attachment must spend
/// identical work budgets across 90° rotations and reflections.
#[test]
fn d4_symmetric_equal_strip_l_clipping_bfs_overlap_and_world_rect_bvh() {
    // 1. L-shape `[0, 16]×[0, 4] ∪ [0, 8]×[4, 16]` (2 H_strips, 2 V_strips)
    //    with a face adding two vertical breakpoints inside the lower-left leaf
    //    vs its 90° rotation `[0, 16]×[0, 8] ∪ [0, 4]×[8, 16]`.
    let clip_work = |rects: &[Rect], faces: &[Rect]| -> usize {
        let mut diag_budget = DiagonalBudget::default();
        let union = build_piece_union(rects, &mut diag_budget).expect("union");
        let features = build_piece_features(&union, &[], faces, &[], dyadic_int(8), 3, rects.len())
            .expect("features");
        assert_eq!(features.h_bvh.len(), features.v_bvh.len());
        let qt =
            build_quadtree(&union, &features, dyadic_int(8), 3.0, MOST_CELLS, 3, None).expect("qt");
        let mut work = crate::mesh::clip::MOST_CLIP_WORK;
        crate::mesh::clip::clip_and_build_mesh_with_work(
            &qt, &features, MOST_CELLS, false, &mut work,
        )
        .expect("clip");
        crate::mesh::clip::MOST_CLIP_WORK - work
    };
    let orig_rects = [rect(0, 0, 16, 4), rect(0, 4, 8, 16)];
    let orig_faces = [rect(2, 0, 6, 8)];
    let d4_transform = |r: Rect, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if op & 4 != 0 {
                *x = 16 - *x;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (16 - *y, *x);
                *x = nx;
                *y = ny;
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let w_orig = clip_work(&orig_rects, &orig_faces);
    for op in 1..8 {
        let tr: Vec<Rect> = orig_rects.iter().map(|&r| d4_transform(r, op)).collect();
        let tf: Vec<Rect> = orig_faces.iter().map(|&r| d4_transform(r, op)).collect();
        let w = clip_work(&tr, &tf);
        assert_eq!(
            w_orig, w,
            "equal-strip L-shape clipping work must match under all D_4 op={op}: orig={w_orig}, op={w}"
        );
    }

    // 2. Two-strip and asymmetric-depth 3-strip BFS `overlaps_scaled_budgeted`:
    //    hitting first child vs its reflection must consume identical visits
    //    and accept/refuse identically.
    let bvh = crate::mesh::strip_bvh::StripBvh::build(
        &[rect(0, 0, 10, 10), rect(20, 0, 30, 10)],
        (0, 0),
        true,
    );
    let mut left_budget = 100usize;
    let mut right_budget = 100usize;
    assert_eq!(
        bvh.overlaps_scaled_budgeted(2, 2, 8, 8, 0, &mut left_budget),
        Ok(true)
    );
    assert_eq!(
        bvh.overlaps_scaled_budgeted(22, 2, 28, 8, 0, &mut right_budget),
        Ok(true)
    );
    let left_cost = 100 - left_budget;
    let right_cost = 100 - right_budget;
    assert_eq!(left_cost, 3);
    assert_eq!(
        left_cost, right_cost,
        "BFS overlap cost must match across reflected children: left={left_cost}, right={right_cost}"
    );
    let mut tight_l = left_cost - 1;
    let mut tight_r = right_cost - 1;
    assert_eq!(
        bvh.overlaps_scaled_budgeted(2, 2, 8, 8, 0, &mut tight_l),
        Err(())
    );
    assert_eq!(
        bvh.overlaps_scaled_budgeted(22, 2, 28, 8, 0, &mut tight_r),
        Err(())
    );
    let bvh3_orig = crate::mesh::strip_bvh::StripBvh::build(
        &[
            rect(0, 0, 10, 10),
            rect(20, 0, 30, 10),
            rect(100, 0, 110, 10),
        ],
        (0, 0),
        true,
    );
    let bvh3_refl = crate::mesh::strip_bvh::StripBvh::build(
        &[
            rect(0, 0, 10, 10),
            rect(80, 0, 90, 10),
            rect(100, 0, 110, 10),
        ],
        (0, 0),
        true,
    );
    let (mut b3_l, mut b3_r) = (100usize, 100usize);
    assert_eq!(
        bvh3_orig.overlaps_scaled_budgeted(25, 2, 105, 8, 0, &mut b3_l),
        Ok(true)
    );
    assert_eq!(
        bvh3_refl.overlaps_scaled_budgeted(5, 2, 85, 8, 0, &mut b3_r),
        Ok(true)
    );
    assert_eq!(
        100 - b3_l,
        100 - b3_r,
        "asymmetric-depth 3-strip BFS overlap cost must match under reflection"
    );

    // 3. `WorldRectBvh` on 4 pieces arranged in two columns with interleaved Y
    //    centers vs 90° rotation: identical visit counts.
    let pieces_orig = vec![
        (rect(0, 0, 10, 10), 0),
        (rect(0, 20, 10, 30), 1),
        (rect(100, 10, 110, 20), 2),
        (rect(100, 30, 110, 40), 3),
    ];
    let q_orig = rect(0, 0, 10, 40);
    let rot_r = |r: Rect| rect(-r.y1, r.x0, -r.y0, r.x1);
    let pieces_rot: Vec<(Rect, usize)> = pieces_orig.iter().map(|&(r, i)| (rot_r(r), i)).collect();
    let q_rot = rot_r(q_orig);
    let wb_orig = crate::mesh::strip_bvh::WorldRectBvh::build(pieces_orig);
    let wb_rot = crate::mesh::strip_bvh::WorldRectBvh::build(pieces_rot);
    let (mut v_orig, mut v_rot) = (100usize, 100usize);
    let (mut out_orig, mut out_rot) = (Vec::new(), Vec::new());
    assert!(wb_orig.collect_overlapping_budgeted(&q_orig, &mut out_orig, &mut v_orig));
    assert!(wb_rot.collect_overlapping_budgeted(&q_rot, &mut out_rot, &mut v_rot));
    assert_eq!(out_orig.len(), 2);
    assert_eq!(out_rot.len(), 2);
    assert_eq!(
        100 - v_orig,
        100 - v_rot,
        "WorldRectBvh visit budget must stay invariant under 90-degree rotation"
    );
}

/// On a `2^54 nm` horizontal bar with a vertical chord at local `x = 10 nm`
/// and `poly_min_width = 1.0 nm` (`d = 0.5 nm`), centered offsets
/// `(-2^53 + 10) ± 0.5` would both round to `-2^53 + 10`. Relative-offset
/// sampling must keep the low and high `SectionEnds` distinct and preserve the
/// exact nonzero voltage drop in both original and reflected orientations.
#[test]
fn poly_fixed_offset_samples_stay_distinct_at_2_to_54_for_half_nm_offset() {
    let w: i64 = 1i64 << 54;
    let run_bar = |flip: bool| {
        let mut bar = rect(0, 0, w, 2);
        let mut face = rect(0, 0, 10, 2);
        if flip {
            bar = rect(0, 0, w, 2);
            face = rect(w - 10, 0, w, 2);
        }
        let raw = meshed_raw_for_test(
            &[bar],
            MeshSize::Unbounded,
            f64::INFINITY,
            &[],
            &[face],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut DiagonalBudget::default(),
        )
        .expect("2^54 horizontal bar");
        assert_eq!(raw.mesh.cells.len(), 2);
        let fin = raw
            .finalize_sections(
                "poly",
                "a",
                0,
                &mut |n| n,
                &std::collections::HashSet::new(),
                &HashMap::new(),
                &std::collections::HashSet::new(),
                LayerSections::KeepAllDiagonals,
                Some(1.0),
                &mut OrthoBudget::default(),
                &mut DiagonalBudget::default(),
            )
            .expect("finalize 2^54 bar");
        let sec = fin
            .ortho
            .iter()
            .find(|s| s.ends.is_some())
            .expect("vertical chord at x=10 nm must emit SectionEnds");
        sec.ends.clone().expect("ends")
    };
    let (low_orig, high_orig) = run_bar(false);
    let (low_refl, high_refl) = run_bar(true);
    assert_ne!(
        low_orig, high_orig,
        "±0.5 nm offsets at 2^54 nm must not collapse to identical SectionEnds"
    );
    assert_ne!(
        low_refl, high_refl,
        "reflected ±0.5 nm offsets at 2^54 nm must not collapse to identical SectionEnds"
    );
    // For cells `[0, 10]` (center `5`, V = 0) and `[10, 2^54]` (center
    // `2^53 + 5`, V = 1), linear interpolation across `Δx = 2^53` gives
    // `V(10.5) - V(9.5) = 1.0 / 2^53`.
    let eval_drop = |low: &[(i64, f64)], high: &[(i64, f64)], v: [f64; 2]| -> f64 {
        let vl: f64 = low.iter().map(|&(r, w)| w * v[r as usize]).sum();
        let vh: f64 = high.iter().map(|&(r, w)| w * v[r as usize]).sum();
        (vh - vl).abs()
    };
    let expected = 1.0 / ((1i64 << 53) as f64);
    let drop_orig = eval_drop(&low_orig, &high_orig, [0.0, 1.0]);
    let drop_refl = eval_drop(&low_refl, &high_refl, [1.0, 0.0]);
    assert!(
        (drop_orig - expected).abs() <= expected * 1e-9,
        "orig drop={drop_orig:e}, expected={expected:e}, low={low_orig:?}, high={high_orig:?}"
    );
    assert!(
        (drop_refl - expected).abs() <= expected * 1e-9,
        "refl drop={drop_refl:e}, expected={expected:e}, low={low_refl:?}, high={high_refl:?}"
    );
}

/// Boundary-index construction must pre-budget exact `entries + hi_trees`
/// slots before allocating so huge distinct-edge face sets refuse cleanly
/// against the slot budget instead of allocating gigabytes.
#[test]
fn boundary_index_construction_refuses_before_allocating_past_slot_budget() {
    let segs: Vec<(i128, i128, i128)> = (0..1_024i128)
        .map(|k| (k * 10, k * 10, k * 10 + 5))
        .collect();
    let mut full = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    let bvh = crate::mesh::strip_bvh::BoundaryBvh::build_merged_budgeted(segs.clone(), &mut full)
        .expect("1024 segments fit easily");
    let used = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES - full;
    assert!(used > 1_024 * 10);

    // One slot short must fail cleanly before building.
    let mut tight = used - 1;
    assert!(
        crate::mesh::strip_bvh::BoundaryBvh::build_merged_budgeted(segs, &mut tight).is_err(),
        "tight slot budget must refuse boundary index construction"
    );

    // Zero-hit range query spanning `[1, N - 1)` in a power-of-two tree must
    // charge `Theta(log^2 N)` for perpendicular canonical binary searches.
    let mut out = Vec::new();
    let mut work_left = 100_000usize;
    assert!(bvh.collect_vertical_in_scaled_budgeted(
        0,
        100_000,
        10_230,
        100_010,
        0,
        &mut out,
        &mut work_left,
    ));
    assert!(out.is_empty());
    let spent = 100_000 - work_left;
    assert!(
        spent >= 100,
        "zero-hit [1, N-1) range query on N=1024 must debit Theta(log^2 N), got {spent}"
    );
}

/// Feature preparation must deduplicate assigned faces before BVH overlap
/// probing and meter strip-BVH overlap work so twin toothed rails with many
/// gap faces cannot perform unmetered quadratic work.
#[test]
fn feature_preparation_deduplicates_and_meters_twin_rail_gap_faces() {
    let n_teeth = 256i64;
    let h_total = n_teeth * 20 + 20;
    let mut rects = vec![
        rect(0, 0, 10, h_total),
        rect(30, 0, 40, h_total),
        rect(0, h_total - 10, 40, h_total),
    ];
    for k in 0..n_teeth {
        let y0 = k * 20;
        rects.push(rect(-10, y0, 0, y0 + 10));
        rects.push(rect(40, y0, 50, y0 + 10));
    }
    let union = build_piece_union(&rects, &mut DiagonalBudget::default()).expect("twin rail union");
    let gap_face = rect(15, 0, 25, h_total);
    // 1,000 duplicate copies of the same gap face must deduplicate before
    // probing strips so work stays tiny.
    let dup_faces = vec![gap_face; 1_000];
    let mut dup_work = super::MOST_FEATURE_WORK;
    let mut dup_slots = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    let f_dup = super::build_piece_features_with_budgets(
        &union,
        &[],
        &dup_faces,
        &[],
        dyadic_int(10),
        3,
        rects.len(),
        &mut dup_work,
        &mut dup_slots,
    )
    .expect("deduplicated gap faces stay within budget");
    assert_eq!(f_dup.raw_faces.len(), 1);
    let dup_spent = super::MOST_FEATURE_WORK - dup_work;

    // 500 distinct gap faces are metered against `work_left` and refuse
    // cleanly when the work cap is tight.
    let distinct_faces: Vec<Rect> = (0..500i64).map(|k| rect(12, k, 28, h_total)).collect();
    let mut tight_work = dup_spent.saturating_add(200);
    let mut slots = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    let err = super::build_piece_features_with_budgets(
        &union,
        &[],
        &distinct_faces,
        &[],
        dyadic_int(10),
        3,
        rects.len(),
        &mut tight_work,
        &mut slots,
    );
    assert!(
        matches!(
            err,
            Err(crate::mesh::MeshError::Memory(
                crate::mesh::MeshMemoryError::FeatureWork { .. }
            ))
        ),
        "distinct gap faces under tight feature work cap must refuse cleanly"
    );
}

/// Pin-`Face` isolation corner probing on an L-shape, staircase clipping limit
/// precedence (`Cells` vs `Work`), tagged `WorldRectBvh` piece assignment, and
/// `build_piece_union` caller budgets must all stay invariant under rotations
/// and reflections.
#[test]
fn d4_invariance_isolation_probe_staircase_limits_piece_assign_and_union_budget() {
    let d4_rect = |r: Rect, span: i64, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if op & 4 != 0 {
                *x = span - *x;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (span - *y, *x);
                *x = nx;
                *y = ny;
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let d4_pin2 = |(x2, y2): (i128, i128), span: i64, op: usize| -> (i128, i128) {
        let s2 = i128::from(span) * 2;
        let (mut x, mut y) = (x2, y2);
        if op & 4 != 0 {
            x = s2 - x;
        }
        for _ in 0..(op & 3) {
            let (nx, ny) = (s2 - y, x);
            x = nx;
            y = ny;
        }
        (x, y)
    };

    // 1. L-shape pin-face isolation corner probe work must match across all 8 D_4 ops.
    let l_rects = [rect(0, 0, 16, 4), rect(0, 4, 8, 16)];
    let l_face = rect(0, 0, 8, 8);
    let l_pin = (4i128, 4i128);
    let iso_work = |op: usize| -> usize {
        let tr: Vec<Rect> = l_rects.iter().map(|&r| d4_rect(r, 16, op)).collect();
        let tf = [d4_rect(l_face, 16, op)];
        let tp = [d4_pin2(l_pin, 16, op)];
        let union = build_piece_union(&tr, &mut DiagonalBudget::default()).expect("L union");
        let features = build_piece_features(&union, &[], &tf, &tp, dyadic_int(16), 3, tr.len())
            .expect("L features");
        let mut work = 100_000usize;
        super::build_quadtree_with_isolation_work(
            &union,
            &features,
            dyadic_int(16),
            3.0,
            MOST_CELLS,
            3,
            None,
            &mut work,
        )
        .expect("L isolation");
        100_000 - work
    };
    let iso_base = iso_work(0);
    for op in 1..8 {
        assert_eq!(
            iso_base,
            iso_work(op),
            "L-shape isolation corner-probe work drifted for D_4 op={op}"
        );
    }

    // 2. Three-tier staircase (`3, 2, 1` vs `1, 2, 3` cells) with `most = 3`
    //    must report identical error variant (`Cells` vs `Work`) across all
    //    8 D_4 transforms and every tight work cap.
    let stair = [rect(0, 0, 30, 10), rect(0, 10, 20, 20), rect(0, 20, 10, 30)];
    let stair_outcome = |op: usize, budget: usize| -> (u8, usize) {
        let tr: Vec<Rect> = stair.iter().map(|&r| d4_rect(r, 30, op)).collect();
        let union = build_piece_union(&tr, &mut DiagonalBudget::default()).expect("stair union");
        let features = build_piece_features(&union, &[], &[], &[], None, 3, tr.len()).expect("f");
        let space = crate::mesh::coords::CoordSpace::new_exact(union.bound, 2);
        let mut work = budget;
        let err = crate::mesh::clip::initial_no_size_subrects(&space, &features, 3, &mut work)
            .expect_err("staircase exceeds cap=3");
        let kind = match err {
            crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::Cells { .. }) => 1,
            crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::ClipWork { .. }) => 2,
            _ => 3,
        };
        (kind, work)
    };
    for budget in 0..=40 {
        let base = stair_outcome(0, budget);
        for op in 1..8 {
            assert_eq!(
                base,
                stair_outcome(op, budget),
                "staircase limit precedence drifted at budget={budget}, op={op}"
            );
        }
    }

    // 3. Tagged `WorldRectBvh` piece assignment on the 4-box interleaved-Y
    //    fixture (90° rotation) and asymmetric multi-shape piece (reflection).
    let pieces_orig = vec![
        (rect(0, 0, 10, 10), 0),
        (rect(0, 20, 10, 30), 1),
        (rect(100, 10, 110, 20), 2),
        (rect(100, 30, 110, 40), 3),
    ];
    let q_orig = rect(0, 0, 10, 40);
    let rot_r = |r: Rect| rect(-r.y1, r.x0, -r.y0, r.x1);
    let wb_o = crate::mesh::strip_bvh::WorldRectBvh::build(pieces_orig.clone());
    let wb_r = crate::mesh::strip_bvh::WorldRectBvh::build(
        pieces_orig.iter().map(|&(r, t)| (rot_r(r), t)).collect(),
    );
    let (mut vo, mut vr, mut po, mut pr) = (100usize, 100usize, 100usize, 100usize);
    let (mut so, mut sr) = (vec![0usize; 4], vec![0usize; 4]);
    let (mut oo, mut or) = (Vec::new(), Vec::new());
    wb_o.collect_distinct_tags_overlapping_budgeted(&q_orig, 1, &mut so, &mut vo, &mut po, &mut oo)
        .expect("orig assign");
    wb_r.collect_distinct_tags_overlapping_budgeted(
        &rot_r(q_orig),
        1,
        &mut sr,
        &mut vr,
        &mut pr,
        &mut or,
    )
    .expect("rot assign");
    assert_eq!(oo, or);
    assert_eq!(100 - vo, 100 - vr);
    assert_eq!(100 - po, 100 - pr);

    // 4. `build_piece_union` caller budget with outer rect + buried rect
    //    sharing both X edges must spend identical steps under 90° rotation.
    let buried_orig = [rect(0, 0, 100, 100), rect(0, 20, 100, 80)];
    let buried_rot: Vec<Rect> = buried_orig.iter().map(|&r| rot_r(r)).collect();
    let mut b_orig = DiagonalBudget::default();
    let mut b_rot = DiagonalBudget::default();
    build_piece_union(&buried_orig, &mut b_orig).expect("orig union");
    build_piece_union(&buried_rot, &mut b_rot).expect("rot union");
    assert_eq!(
        b_orig.steps_left, b_rot.steps_left,
        "build_piece_union caller diagonal work budget must match under 90-degree rotation"
    );
}

/// Directed level-indexed cut-edge range trees keep cut-halo refinement queries
/// worst-case `O(log^2 N)` even when `N` long cuts alternate above and below an
/// empty gap so every naive bounding-box internal node would span the gap,
/// while still matching exact halo-inclusion and interior-exclusion semantics.
#[test]
fn cut_halo_refinement_is_polylog_across_alternating_gap_cuts() {
    let measure = |n: usize| -> usize {
        let bar = [rect(0, 0, 100_000, 40_000)];
        let mut cuts = Vec::with_capacity(n);
        for k in 0..n {
            let x0 = 1_000 + (k as i64) * 10;
            let x1 = 99_000 - (k as i64) * 10;
            let y0 = if k % 2 == 0 {
                18_900 - (k as i64) * 15
            } else {
                21_080 + (k as i64) * 15
            };
            cuts.push(rect(x0, y0, x1, y0 + 20));
        }
        let union = build_piece_union(&bar, &mut DiagonalBudget::default()).expect("bar union");
        let features = build_piece_features(&union, &cuts, &[], &[], dyadic_int(10), 3, bar.len())
            .expect("features");
        let sh = 2u32;
        let hf = 10i128 << sh;
        let (gap_hit, visits) = features.any_cut_halo_scaled_visits(
            49_000 << sh,
            19_800 << sh,
            51_000 << sh,
            20_200 << sh,
            3,
            hf,
            sh,
        );
        assert!(!gap_hit, "gap query must not refine for n={n}");
        let (halo_hit, _) = features.any_cut_halo_scaled_visits(
            49_000 << sh,
            18_925 << sh,
            51_000 << sh,
            19_000 << sh,
            3,
            hf,
            sh,
        );
        assert!(
            halo_hit,
            "query within 10 nm halo of top edge y=18920 must refine for n={n}"
        );
        visits
    };
    let v64 = measure(64);
    let v512 = measure(512);
    assert!(
        v512 <= v64 * 4 && v512 <= 128,
        "alternating-gap cut-halo query must stay polylog in N: v64={v64}, v512={v512}"
    );

    // A leaf wholly contained inside one wide cut must not trigger halo
    // refinement, whereas a leaf within the cut's adaptive halo (`lvl = 2 < 3`
    // at `h_fine = 100`, `halo = 400 nm`) outside its right edge must refine.
    let plate = [rect(0, 0, 2_400, 2_400)];
    let wide_cut = [rect(200, 200, 1_800, 1_800)];
    let union = build_piece_union(&plate, &mut DiagonalBudget::default()).expect("plate union");
    let features =
        build_piece_features(&union, &wide_cut, &[], &[], dyadic_int(100), 3, plate.len())
            .expect("features");
    let sh = 2u32;
    let (inside_hit, _) = features.any_cut_halo_scaled_visits(
        600 << sh,
        600 << sh,
        1_400 << sh,
        1_400 << sh,
        3,
        100 << sh,
        sh,
    );
    assert!(
        !inside_hit,
        "leaf wholly inside wide cut must not refine via cut halo"
    );
    let (outside_hit, _) = features.any_cut_halo_scaled_visits(
        1_900 << sh,
        600 << sh,
        2_000 << sh,
        1_400 << sh,
        3,
        100 << sh,
        sh,
    );
    assert!(
        outside_hit,
        "leaf within halo of wide cut's right edge must refine"
    );
}

/// Reflecting an unequal-depth rank-tree union fixture (`[0,1]`, `[1,3]`,
/// `[1,2]` across `x = 1.5`) or overlapping exits (`[0,2]`, `[0,3]`, `[1,2]`)
/// must spend identical `build_piece_union` budget across all 8 `D_4`
/// symmetries and agree at the exact accept/refuse boundary.
#[test]
fn build_piece_union_step_budget_is_reflection_invariant_on_unequal_depth_tree() {
    let d4_rect = |r: Rect, span: i64, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        if op & 4 != 0 {
            for (x, _) in &mut pts {
                *x = span - *x;
            }
        }
        for _ in 0..(op & 3) {
            for (x, y) in &mut pts {
                let (nx, ny) = (span - *y, *x);
                *x = nx;
                *y = ny;
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let fixtures: [&[Rect]; 2] = [
        &[rect(0, 0, 1, 1), rect(1, 0, 3, 1), rect(1, 0, 2, 1)],
        &[rect(0, 0, 2, 1), rect(0, 0, 3, 1), rect(1, 0, 2, 1)],
    ];
    for (fi, rects) in fixtures.iter().enumerate() {
        let measure = |op: usize, cap: usize| -> Result<usize, crate::Raised> {
            let tr: Vec<Rect> = rects.iter().map(|&r| d4_rect(r, 3, op)).collect();
            let mut b = DiagonalBudget {
                steps_left: cap,
                ..DiagonalBudget::default()
            };
            build_piece_union(&tr, &mut b)?;
            Ok(cap - b.steps_left)
        };
        let spent = measure(0, 10_000).expect("full union");
        for op in 0..8 {
            assert_eq!(
                measure(op, 10_000).expect("d4 union"),
                spent,
                "fixture {fi} spent steps drifted for D_4 op={op}"
            );
            assert_eq!(
                measure(op, spent).expect("exact-budget union"),
                spent,
                "fixture {fi} exact-budget accept drifted for D_4 op={op}"
            );
            assert!(
                measure(op, spent - 1).is_err(),
                "fixture {fi} exact-budget refusal drifted for D_4 op={op}"
            );
        }
    }
}

/// On a `[0, 50]^2` leaf with 10 nm grid lines, a right protrusion at
/// `y = [25, 40]`, and a top protrusion at `x = [25, 30]`, both `H_strips` and
/// `V_strips` tie on snapped strip-size profile `[15, 10, 5]` while covering
/// different distinct cell counts on their first two strips (`20` vs `25`).
/// Dual-cover symmetric execution and `D_4`-invariant strip bucketing must keep
/// `Cells` vs `Work` error precedence and remaining work identical across all 8
/// `D_4` transforms and every tight work budget.
#[test]
fn clipping_equal_strip_size_tie_preserves_cells_vs_work_precedence_under_d4() {
    let d4_rect = |r: Rect, span: i64, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        if op & 4 != 0 {
            for (x, _) in &mut pts {
                *x = span - *x;
            }
        }
        for _ in 0..(op & 3) {
            for (x, y) in &mut pts {
                let (nx, ny) = (span - *y, *x);
                *x = nx;
                *y = ny;
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let grid_faces: Vec<Rect> = (0..5i64)
        .flat_map(|k| {
            [
                rect(k * 10, 0, (k + 1) * 10, 50),
                rect(0, k * 10, 50, (k + 1) * 10),
            ]
        })
        .collect();
    // Case 1: `H_strips`/`V_strips` tie `[15, 10, 5]` with `20` vs `25` cells
    // on the first two strips (transpose stress).
    // Case 2: Equal-size reflection strips (`5`-cell overlapping vs disjoint)
    // within one strip cover (Y-reflection stress).
    let pieces: [Vec<Rect>; 2] = [
        vec![
            rect(0, 0, 50, 50),
            rect(50, 25, 60, 40),
            rect(25, 50, 30, 60),
        ],
        vec![
            rect(0, 0, 50, 50),
            rect(50, 25, 60, 30),
            rect(50, 30, 60, 40),
        ],
    ];
    for (ci, shapes) in pieces.iter().enumerate() {
        let sh = 2u32;
        for cap in [Some(20usize), Some(25usize)] {
            let run_case = |op: usize,
                            budget: usize|
             -> (Result<usize, crate::mesh::clip::ClipLimit>, usize) {
                let tr: Vec<Rect> = shapes.iter().map(|&r| d4_rect(r, 60, op)).collect();
                let tf: Vec<Rect> = grid_faces.iter().map(|&r| d4_rect(r, 60, op)).collect();
                let leaf = d4_rect(rect(0, 0, 50, 50), 60, op);
                let union =
                    build_piece_union(&tr, &mut DiagonalBudget::default()).expect("tie union");
                let features =
                    build_piece_features(&union, &[], &tf, &[], dyadic_int(50), 3, tr.len())
                        .expect("tie features");
                if ci == 0 {
                    assert_eq!(features.h_bvh.len(), features.v_bvh.len());
                }
                let q = [
                    (i128::from(leaf.x0) - i128::from(union.bound.x0)) << sh,
                    (i128::from(leaf.y0) - i128::from(union.bound.y0)) << sh,
                    (i128::from(leaf.x1) - i128::from(union.bound.x0)) << sh,
                    (i128::from(leaf.y1) - i128::from(union.bound.y0)) << sh,
                ];
                let mut work = budget;
                let res = crate::mesh::clip::clip_leaf_exact_subrects_for_test(
                    q, sh, &features, false, cap, &mut work,
                )
                .map(|v| v.len());
                (res, work)
            };
            let mut saw_work = false;
            let mut saw_cells_or_ok = false;
            let max_budget = if cap == Some(25) { 800 } else { 600 };
            for budget in 0..=max_budget {
                let base = run_case(0, budget);
                match base.0 {
                    Err(crate::mesh::clip::ClipLimit::Work) => saw_work = true,
                    Err(crate::mesh::clip::ClipLimit::Cells(_)) | Ok(_) => saw_cells_or_ok = true,
                }
                for op in 1..8 {
                    assert_eq!(
                        base,
                        run_case(op, budget),
                        "clip case {ci} cap={cap:?} budget={budget} drifted at D_4 op={op}"
                    );
                }
            }
            assert!(
                saw_work && saw_cells_or_ok,
                "case {ci} cap={cap:?} sweep must span both Work and Cells/Ok outcomes"
            );
        }
    }
}

/// On an exact L-shaped `poly` mesh with a `[0, 20] x [0, 1]` foot and a
/// `[0, 2] x [0, 2^54 + 8]` riser, centered `f64` endpoints for `y = [0, 1]`
/// collapse to `-2^53 - 4` even though world edges `0.0` and `1.0` are
/// distinct. Keeping transverse coordinates exact through clearance lookup and
/// sampling preserves `SectionEnds` and the exact fixed-offset voltage drop.
#[test]
fn poly_sampling_preserves_1nm_chord_on_2_to_54_plus_8_l_shape() {
    let riser_h = (1i64 << 54) + 8;
    let orig = [rect(0, 0, 20, 1), rect(0, 0, 2, riser_h)];
    let reflected = [rect(0, 0, 20, 1), rect(18, 0, 20, riser_h)];

    // Confirm centered `f64` endpoints genuinely collapse on this geometry.
    let space = crate::mesh::coords::CoordSpace::new_exact(rect(0, 0, 20, riser_h), 2);
    assert_eq!(
        space.local_int_to_centered_f64(0, false),
        space.local_int_to_centered_f64(1, false),
        "expected centered f64 endpoints for y=[0, 1] to collapse on 2^54 + 8 piece"
    );

    let eval_drop = |shapes: &[Rect], chord_x: f64, h_fine: MeshSize| -> f64 {
        let mut diag_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            shapes,
            h_fine,
            f64::INFINITY,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut diag_budget,
        )
        .expect("exact L-shape mesh");
        let graph = RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| n,
            &std::collections::HashSet::new(),
            &HashMap::new(),
            &std::collections::HashSet::new(),
        );
        let extracted = crate::mesh::ortho::extract_ortho_sections(
            &raw.mesh,
            &raw.face_geom,
            &raw.x_line_faces,
            &raw.y_line_faces,
            &graph,
            &[],
            &raw.features,
            &raw.odd_pin_x_flanks,
            &raw.odd_pin_y_flanks,
            0,
            Some(1.0),
            &mut OrthoBudget::default(),
        )
        .expect("poly ortho sections");
        let target = extracted
            .sections
            .iter()
            .find(|sec| match sec.run.span {
                Span::Axis {
                    axis: Axis::X,
                    at,
                    low,
                    high,
                } => at == chord_x && low == 0 && high == 1,
                _ => false,
            })
            .expect("missing 1 nm chord section at foot-riser junction");
        let (low_w, high_w) = target
            .ends
            .as_ref()
            .expect("1 nm chord on 2^54 + 8 L-shape must keep non-empty fixed-offset SectionEnds");
        let sum_low: f64 = low_w.iter().map(|&(_, w)| w).sum();
        let sum_high: f64 = high_w.iter().map(|&(_, w)| w).sum();
        assert!((sum_low - 1.0).abs() < 1e-12, "low weights sum={sum_low}");
        assert!(
            (sum_high - 1.0).abs() < 1e-12,
            "high weights sum={sum_high}"
        );
        assert_ne!(
            low_w, high_w,
            "fixed-offset SectionEnds must sample distinct sides of the 1 nm chord"
        );
        // Linear potential `V(x) = x` across the foot (`x in [0, 20]`):
        // fixed offsets at `chord_x ± 0.5 nm` must measure exact `1.0 V` drop.
        let pot = |weights: &[(i64, f64)]| -> f64 {
            weights
                .iter()
                .map(|&(r, w)| {
                    let c = raw.mesh.cells[r as usize];
                    w * 0.5 * (c[0] + c[2])
                })
                .sum()
        };
        (pot(high_w) - pot(low_w)).abs()
    };

    for h_fine in [MeshSize::Unbounded, MeshSize::int(1u64 << 50)] {
        let d_orig = eval_drop(&orig, 2.0, h_fine);
        let d_refl = eval_drop(&reflected, 18.0, h_fine);
        assert!(
            (d_orig - 1.0).abs() < 1e-9,
            "h_fine={h_fine:?}: expected 1.0 V fixed-offset drop on original L-shape, got {d_orig}"
        );
        assert!(
            (d_refl - 1.0).abs() < 1e-9,
            "h_fine={h_fine:?}: expected 1.0 V fixed-offset drop on reflected L-shape, got {d_refl}"
        );
    }
}

/// Meshing `[0, 0, 40, 1] ∪ [0, 1, 8, 2^54 + 8]` with `h_fine = 2^63` stays in
/// exact scaled-integer coordinates: the 1 nm arm is never silently dropped.
/// Orientations placing the 1 nm arm at representable world `[0, 1]` succeed
/// and preserve the exact 1 nm cell, while orientations rotating the 1 nm arm
/// to unrepresentable world `[2^54 + 7, 2^54 + 8]` refuse with
/// `Raised::Overflow` on world-edge collapse instead of silently discarding it.
#[test]
fn huge_dyadic_target_preserves_1nm_arm_in_exact_coords() {
    let riser_h = (1i64 << 54) + 8;
    let base_rects = [rect(0, 0, 40, 1), rect(0, 1, 8, riser_h)];
    // Midpoint of the `[8, 40] × [0, 1]` 1 nm arm in doubled world coords.
    let base_arm_mid2 = (48i128, 1i128);
    let d4_geom = |op: usize| -> (Vec<Rect>, (i128, i128)) {
        let xform = |(x, y): (i128, i128)| -> (i128, i128) {
            let (mut px, mut py) = (x, y);
            if op & 4 != 0 {
                px = -px;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (-py, px);
                px = nx;
                py = ny;
            }
            (px, py)
        };
        let raw_rects: Vec<[i128; 4]> = base_rects
            .iter()
            .map(|r| {
                let (ax, ay) = xform((i128::from(r.x0), i128::from(r.y0)));
                let (bx, by) = xform((i128::from(r.x1), i128::from(r.y1)));
                [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
            })
            .collect();
        let min_x = raw_rects.iter().map(|r| r[0]).min().unwrap();
        let min_y = raw_rects.iter().map(|r| r[1]).min().unwrap();
        let shifted: Vec<Rect> = raw_rects
            .into_iter()
            .map(|r| {
                rect(
                    (r[0] - min_x) as i64,
                    (r[1] - min_y) as i64,
                    (r[2] - min_x) as i64,
                    (r[3] - min_y) as i64,
                )
            })
            .collect();
        let (mx2, my2) = xform(base_arm_mid2);
        (shifted, (mx2 - 2 * min_x, my2 - 2 * min_y))
    };

    let mut expected_cells = None;
    let mut ok_count = 0usize;
    let mut overflow_count = 0usize;
    for op in 0..8 {
        let (tr, (mx2, my2)) = d4_geom(op);
        let arm_at_origin = mx2 == 1 || my2 == 1;
        let res = meshed(
            &tr,
            MeshSize::int(1u64 << 63),
            f64::INFINITY,
            &[],
            MOST_CELLS,
        );
        if arm_at_origin {
            ok_count += 1;
            let mesh = res
                .unwrap_or_else(|e| panic!("representable 1 nm arm failed for D_4 op={op}: {e:?}"));
            match expected_cells {
                None => expected_cells = Some(mesh.cells.len()),
                Some(n) => assert_eq!(
                    mesh.cells.len(),
                    n,
                    "cell count drifted for D_4 op={op}: got {}, expected {n}",
                    mesh.cells.len()
                ),
            }
            let arm_cells = mesh.at_exact(mx2, my2);
            assert_eq!(
                arm_cells.len(),
                1,
                "1 nm arm lost under huge dyadic target for D_4 op={op}: cells={:?}",
                mesh.cells
            );
            let c = mesh.cells[arm_cells[0]];
            let w = (c[2] - c[0]).abs();
            let h = (c[3] - c[1]).abs();
            let (lo_side, hi_side) = (w.min(h), w.max(h));
            assert!(
                (lo_side - 1.0).abs() < 1e-9 && hi_side >= 32.0 - 1e-9,
                "1 nm arm cell dimensions corrupted for D_4 op={op}: box={c:?}"
            );
        } else {
            overflow_count += 1;
            let err = res.expect_err("1 nm arm at 2^54+7..2^54+8 must refuse world-edge collapse");
            assert!(
                matches!(err, Raised::Overflow(_)),
                "expected Overflow on collapsed world edge for D_4 op={op}, got {err:?}"
            );
        }
    }
    assert_eq!((ok_count, overflow_count), (4, 4));
}

/// Bisecting a huge power-of-two root square (`h_fine = 2^62`) to separate two
/// pins `1 nm` (or `0.5 nm`) apart consumes trailing zeros of the root side
/// instead of overflowing `scale_shift`, isolating both pins in exact integer
/// coordinates across all 8 `D_4` orientations.
#[test]
fn trailing_zero_bisection_on_large_power_of_two_target_stays_exact() {
    let base_piece = [rect(0, 0, 100, 100)];
    let d4_pin2 = |(x2, y2): (i128, i128), op: usize| -> (i128, i128) {
        let s2 = 200i128;
        let (mut x, mut y) = (x2, y2);
        if op & 4 != 0 {
            x = s2 - x;
        }
        for _ in 0..(op & 3) {
            let (nx, ny) = (s2 - y, x);
            x = nx;
            y = ny;
        }
        (x, y)
    };
    for pin_pair in [((20i128, 50i128), (22i128, 50i128)), ((20, 50), (21, 50))] {
        let mut expected_cells = None;
        for op in 0..8 {
            let p0 = d4_pin2(pin_pair.0, op);
            let p1 = d4_pin2(pin_pair.1, op);
            let mut diag_budget = DiagonalBudget::default();
            let raw = meshed_raw_for_test(
                &base_piece,
                MeshSize::int(1u64 << 62),
                f64::INFINITY,
                &[],
                &[],
                &[p0, p1],
                MOST_CELLS,
                LayerSections::None,
                &mut diag_budget,
            )
            .unwrap_or_else(|e| {
                panic!("trailing-zero bisection failed for pins={pin_pair:?}, op={op}: {e:?}")
            });
            match expected_cells {
                None => expected_cells = Some(raw.mesh.cells.len()),
                Some(n) => assert_eq!(
                    raw.mesh.cells.len(),
                    n,
                    "cell count drifted for pins={pin_pair:?}, op={op}"
                ),
            }
            let c0 = raw.mesh.at_exact(p0.0, p0.1);
            let c1 = raw.mesh.at_exact(p1.0, p1.1);
            assert!(
                !c0.is_empty() && !c1.is_empty(),
                "pin lookup failed for pins={pin_pair:?}, op={op}"
            );
            assert!(
                c0.iter().all(|a| !c1.contains(a)),
                "distinct pins must not share a mesh cell after bisection: c0={c0:?}, c1={c1:?}"
            );
        }
    }
}

/// Multi-leaf clipping across symmetric leaves where one quadrant triggers a
/// `Cells` refusal and an opposite quadrant burns heavy feature work must
/// return identical `(error_kind, remaining_work)` across all 8 `D_4`
/// orientations and every tight work budget.
#[test]
fn multi_leaf_clipping_refusal_precedence_is_d4_invariant() {
    let d4_rect = |r: Rect, span: i64, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        if op & 4 != 0 {
            for (x, _) in &mut pts {
                *x = span - *x;
            }
        }
        for _ in 0..(op & 3) {
            for (x, y) in &mut pts {
                let (nx, ny) = (span - *y, *x);
                *x = nx;
                *y = ny;
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    // 200 x 200 square with `h_fine = 100` -> 4 symmetric 100 x 100 quadrant leaves:
    // - Quadrant (0, 0): 10x10 grid of faces -> ~400 cells, quickly tripping `most = 100`.
    // - Quadrant (1, 1): 45 thin parallel vertical strips -> ~91 cells (below `most = 100`)
    //   with higher boundary-query work.
    let square = [rect(0, 0, 200, 200)];
    let mut base_faces = Vec::new();
    for k in 0..10i64 {
        base_faces.push(rect(k * 10, 0, k * 10 + 5, 100));
        base_faces.push(rect(0, k * 10, 100, k * 10 + 5));
    }
    for k in 0..45i64 {
        base_faces.push(rect(101 + k * 2, 100, 102 + k * 2, 200));
    }
    let run_case = |op: usize, budget: usize| -> (u8, usize) {
        let tr: Vec<Rect> = square.iter().map(|&r| d4_rect(r, 200, op)).collect();
        let tf: Vec<Rect> = base_faces.iter().map(|&r| d4_rect(r, 200, op)).collect();
        let union = build_piece_union(&tr, &mut DiagonalBudget::default()).expect("union");
        let features = build_piece_features(&union, &[], &tf, &[], dyadic_int(100), 3, tr.len())
            .expect("features");
        let qt = build_quadtree(&union, &features, dyadic_int(100), 3.0, MOST_CELLS, 3, None)
            .expect("qt");
        assert_eq!(qt.leaves.len(), 4);
        let mut work = budget;
        let err = match crate::mesh::clip::clip_and_build_mesh_with_work(
            &qt, &features, 100, false, &mut work,
        ) {
            Ok(_) => panic!("quadrant (0,0) exceeds cell cap=100"),
            Err(e) => e,
        };
        let kind = match err {
            crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::Cells { .. }) => 1,
            crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::ClipWork { .. }) => 2,
            _ => 3,
        };
        (kind, work)
    };

    let mut saw_work = false;
    let mut saw_cells = false;
    for budget in (0..=4_000).step_by(37) {
        let base = run_case(0, budget);
        if base.0 == 1 {
            saw_cells = true;
        } else if base.0 == 2 {
            saw_work = true;
        }
        for op in 1..8 {
            assert_eq!(
                base,
                run_case(op, budget),
                "multi-leaf refusal precedence drifted at budget={budget}, D_4 op={op}"
            );
        }
    }
    assert!(
        saw_work && saw_cells,
        "multi-leaf budget sweep must span both Work and Cells refusal outcomes"
    );
}

/// Quarter-nanometre `RootAnchorOverride` shifts with `pad_coarse = false` must
/// still size the root square to cover the entire piece without dropping metal.
#[test]
fn quarter_nm_anchor_shift_without_pad_coarse_preserves_full_metal_area() {
    let square = [rect(0, 0, 16, 16)];
    let union = build_piece_union(&square, &mut DiagonalBudget::default()).expect("union");
    let features =
        build_piece_features(&union, &[], &[], &[], dyadic_int(16), 3, 1).expect("features");
    for (sx, sy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1), (3, -5), (-17, 19)] {
        let anchor = RootAnchorOverride {
            shift_x_qnm: sx,
            shift_y_qnm: sy,
            pad_coarse: false,
        };
        let qt = build_quadtree(
            &union,
            &features,
            dyadic_int(16),
            3.0,
            MOST_CELLS,
            3,
            Some(anchor),
        )
        .expect("shifted quadtree");
        let clipped =
            crate::mesh::clip::clip_and_build_mesh(&qt, &features, MOST_CELLS, false, false)
                .expect("shifted clip");
        let area: f64 = clipped
            .mesh
            .cells
            .iter()
            .map(|c| (c[2] - c[0]) * (c[3] - c[1]))
            .sum();
        assert!(
            (area - 256.0).abs() < 1e-9,
            "shift=({sx},{sy}) qnm dropped metal: area={area}, cells={:?}",
            clipped.mesh.cells
        );
        let min_x = clipped
            .mesh
            .cells
            .iter()
            .map(|c| c[0])
            .fold(f64::INFINITY, f64::min);
        let max_x = clipped
            .mesh
            .cells
            .iter()
            .map(|c| c[2])
            .fold(f64::NEG_INFINITY, f64::max);
        let min_y = clipped
            .mesh
            .cells
            .iter()
            .map(|c| c[1])
            .fold(f64::INFINITY, f64::min);
        let max_y = clipped
            .mesh
            .cells
            .iter()
            .map(|c| c[3])
            .fold(f64::NEG_INFINITY, f64::max);
        assert_eq!(
            (min_x, max_x, min_y, max_y),
            (0.0, 16.0, 0.0, 16.0),
            "shift=({sx},{sy}) qnm clipped piece extent"
        );
    }
}

/// Multi-leaf clipping must charge leaf-ordering work against `work_left`
/// before sorting or allocating per-leaf buffers.
#[test]
fn collect_kept_subrects_charges_leaf_ordering_before_allocating() {
    let square = [rect(0, 0, 64, 64)];
    let union = build_piece_union(&square, &mut DiagonalBudget::default()).expect("union");
    let features =
        build_piece_features(&union, &[], &[], &[], dyadic_int(4), 3, 1).expect("features");
    let qt = build_quadtree(&union, &features, dyadic_int(4), 3.0, MOST_CELLS, 3, None)
        .expect("quadtree");
    assert!(qt.leaves.len() >= 4);
    let order_cost = crate::mesh::strip_bvh::sort_step_cost(qt.leaves.len()).max(qt.leaves.len());
    for budget in [0usize, order_cost.saturating_sub(1)] {
        let mut work = budget;
        let err = match crate::mesh::clip::clip_and_build_mesh_with_work(
            &qt, &features, MOST_CELLS, false, &mut work,
        ) {
            Ok(_) => panic!("budget={budget} < order_cost={order_cost} must refuse"),
            Err(e) => e,
        };
        assert!(
            matches!(
                err,
                crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::ClipWork { .. })
            ),
            "expected ClipWork refusal at budget={budget}"
        );
        assert_eq!(work, 0);
    }
}

/// Pin-face isolation must probe every leaf touching a `(pin, face)` pair
/// (at most 4 sharing `pin`) without early exit, keeping isolation work and
/// budget refusals invariant across `D_4` on both quadtree and unbounded paths.
#[test]
fn pin_face_isolation_work_is_d4_invariant_on_asymmetric_cut_witness() {
    let d4_rect = |r: Rect, op: usize| -> Rect {
        let map = |mut x: i64, mut y: i64| {
            if op & 4 != 0 {
                x = -x;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (-y, x);
                x = nx;
                y = ny;
            }
            (x, y)
        };
        let (ax, ay) = map(r.x0, r.y0);
        let (bx, by) = map(r.x1, r.y1);
        rect(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
    };
    let d4_pin2 = |(mut x, mut y): (i128, i128), op: usize| -> (i128, i128) {
        if op & 4 != 0 {
            x = -x;
        }
        for _ in 0..(op & 3) {
            let (nx, ny) = (-y, x);
            x = nx;
            y = ny;
        }
        (x, y)
    };
    let metal = rect(0, 0, 16, 8);
    let cut = rect(6, 2, 7, 6);
    let face = rect(6, 2, 10, 6);
    let pin = (16i128, 8i128);

    for h_fine in [dyadic_int(8), None] {
        let run_case = |op: usize, budget: usize| -> (bool, usize) {
            let tm = [d4_rect(metal, op)];
            let tc = [d4_rect(cut, op)];
            let tf = [d4_rect(face, op)];
            let tp = [d4_pin2(pin, op)];
            let union = build_piece_union(&tm, &mut DiagonalBudget::default()).expect("union");
            let features =
                build_piece_features(&union, &tc, &tf, &tp, h_fine, 3, 1).expect("features");
            let mut work = budget;
            let ok = super::build_quadtree_with_isolation_work(
                &union, &features, h_fine, 3.0, MOST_CELLS, 3, None, &mut work,
            )
            .is_ok();
            (ok, work)
        };
        let (ok_full, rem_full) = run_case(0, 10_000);
        assert!(ok_full);
        let needed = 10_000 - rem_full;
        assert!(needed > 0);
        let mut saw_err = false;
        let mut saw_ok = false;
        for budget in 0..=(needed + 4) {
            let base = run_case(0, budget);
            if base.0 {
                saw_ok = true;
            } else {
                saw_err = true;
            }
            for op in 1..8 {
                assert_eq!(
                    base,
                    run_case(op, budget),
                    "isolation drifted for h_fine={h_fine:?}, budget={budget}, D_4 op={op}"
                );
            }
        }
        assert!(saw_err && saw_ok);
    }
}

/// Feature preparation must charge raw input lengths before filtering,
/// reserving `raw_faces`, or sorting so oversized cut/face/pin inputs refuse
/// immediately against `work_left`.
#[test]
fn build_piece_features_charges_input_len_before_scanning_or_reserving() {
    let square = [rect(0, 0, 10, 10)];
    let union = build_piece_union(&square, &mut DiagonalBudget::default()).expect("union");
    let many_rects = vec![rect(2, 2, 4, 4); 200];
    let many_pins = vec![(10i128, 10i128); 200];

    // 0. Zero work budget must refuse immediately on a nonempty union before
    //    building `StripBvh` or collecting critical coordinates, even with no
    //    cuts, faces, or pins.
    let mut zero_work = 0usize;
    let mut zero_slots = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    assert!(matches!(
        super::build_piece_features_with_budgets(
            &union,
            &[],
            &[],
            &[],
            dyadic_int(10),
            3,
            1,
            &mut zero_work,
            &mut zero_slots,
        ),
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::FeatureWork { .. }
        ))
    ));
    assert_eq!(zero_work, 0);

    for (cuts, faces, pins) in [
        (&many_rects[..], &[][..], &[][..]),
        (&[][..], &many_rects[..], &[][..]),
        (&[][..], &[][..], &many_pins[..]),
    ] {
        let mut work = 50usize;
        let mut slots = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
        let err = super::build_piece_features_with_budgets(
            &union,
            cuts,
            faces,
            pins,
            dyadic_int(10),
            3,
            1,
            &mut work,
            &mut slots,
        );
        assert!(
            matches!(
                err,
                Err(crate::mesh::MeshError::Memory(
                    crate::mesh::MeshMemoryError::FeatureWork { .. }
                ))
            ),
            "expected immediate feature work-budget refusal"
        );
        assert_eq!(work, 0);
    }
}

/// `LocalCellBvh` queries in `poly` sampling, orthogonal chord completion, and
/// diagonal finalization must charge traversal levels and leaf batches before
/// appending candidates so tight step budgets refuse without collecting
/// thousands of cell indices.
#[test]
fn section_extraction_charges_cell_bvh_traversal_before_appending_candidates() {
    let bar = [rect(0, 0, 2, 30_000)];
    let split_face = [rect(0, 0, 1, 30_000)];
    let mut diag_budget = DiagonalBudget::default();
    let raw = meshed_raw_for_test(
        &bar,
        MeshSize::Unbounded,
        3.0,
        &[],
        &split_face,
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut diag_budget,
    )
    .expect("long split bar mesh");
    assert!(
        raw.mesh.cells.len() >= 10_000,
        "expected >= 10,000 cells, got {}",
        raw.mesh.cells.len()
    );

    // 1. Direct BVH queries with `steps_left = 1` refuse at depth 1 with ZERO
    //    candidates appended.
    let full_query = [-2.0, -15_001.0, 2.0, 15_001.0];
    let mut cands = Vec::new();
    let mut left = 1usize;
    let res =
        raw.mesh
            .cell_bvh
            .collect_touching_with_charge(&full_query, &mut cands, &mut |cost| {
                if cost > left {
                    left = 0;
                    Err(())
                } else {
                    left -= cost;
                    Ok(())
                }
            });
    assert!(res.is_err());
    assert!(
        cands.is_empty(),
        "tight step budget must refuse before appending any cell candidates: len={}",
        cands.len()
    );

    let diag_line = crate::mesh::coords::LocalDiagLine::new(&raw.mesh.space, 0, 0, 2, 30_000, true);
    let mut diag_cands = Vec::new();
    let mut d_left = 1usize;
    let d_res = raw
        .mesh
        .cell_bvh
        .collect_overlapping_diagonal_line_with_charge(&diag_line, &mut diag_cands, &mut |cost| {
            if cost > d_left {
                d_left = 0;
                Err(())
            } else {
                d_left -= cost;
                Ok(())
            }
        });
    assert!(d_res.is_err());
    assert!(
        diag_cands.is_empty(),
        "diagonal BVH query must refuse before appending candidates: len={}",
        diag_cands.len()
    );

    // 2. End-to-end `sample_line_weights` with 1 step left refuses immediately
    //    without charging more than 1 step.
    let graph = RootGraph::build(
        &raw.mesh,
        0,
        &mut |n| n,
        &std::collections::HashSet::new(),
        &HashMap::new(),
        &std::collections::HashSet::new(),
    );
    let mut acc = BTreeMap::new();
    let mut sample_left = 1usize;
    let sample_res = crate::mesh::ortho::sample_line_weights(
        &raw.mesh,
        &raw.face_geom,
        &graph,
        Axis::X,
        1,
        0,
        30_000,
        &mut acc,
        &mut |cost| {
            if cost > sample_left {
                sample_left = 0;
                Err(Raised::Memory("step cap".into()))
            } else {
                sample_left -= cost;
                Ok(())
            }
        },
    );
    assert!(sample_res.is_err());
    assert!(acc.is_empty());

    // 3. Direct chord-completion query `collect_chord_cells` with tight
    //    `OrthoBudget` refuses inside `cell_bvh.collect_touching_with_charge`
    //    before collecting thousands of cells along the 30,000 nm chord.
    let mut chord_budget = OrthoBudget {
        steps_left: 5,
        ..OrthoBudget::default()
    };
    let chord_res = crate::mesh::ortho::collect_chord_cells(
        &raw.mesh,
        &raw.face_geom,
        &raw.x_line_faces,
        Axis::X,
        crate::mesh::coords::ExactCoord::from_int(1),
        0,
        30_000,
        &mut chord_budget,
    );
    assert!(chord_res.is_err());
    assert!(
        chord_budget.steps_left < 5,
        "collect_chord_cells must spend traversal steps before refusing: left={}",
        chord_budget.steps_left
    );

    // 4. End-to-end `extract_ortho_sections` with tight `OrthoBudget` refuses
    //    cleanly (both with natural runs and when reaching chord completion).
    let mut tight_ortho = OrthoBudget {
        steps_left: 5,
        ..OrthoBudget::default()
    };
    let ortho_res = crate::mesh::ortho::extract_ortho_sections(
        &raw.mesh,
        &raw.face_geom,
        &raw.x_line_faces,
        &raw.y_line_faces,
        &graph,
        &[],
        &raw.features,
        &raw.odd_pin_x_flanks,
        &raw.odd_pin_y_flanks,
        0,
        Some(1.0),
        &mut tight_ortho,
    );
    assert!(ortho_res.is_err());

    let empty_lines = BTreeMap::new();
    let mut completion_ortho = OrthoBudget {
        steps_left: 16,
        ..OrthoBudget::default()
    };
    let completion_res = crate::mesh::ortho::extract_ortho_sections(
        &raw.mesh,
        &raw.face_geom,
        &empty_lines,
        &empty_lines,
        &graph,
        &[],
        &raw.features,
        &raw.odd_pin_x_flanks,
        &raw.odd_pin_y_flanks,
        0,
        None,
        &mut completion_ortho,
    );
    assert!(completion_res.is_err());
    assert!(
        completion_ortho.steps_left < 16,
        "chord-completion path must charge steps before refusing: left={}",
        completion_ortho.steps_left
    );
}

/// Sectionless meshing (`LayerSections::None`) must emit bit-for-bit identical
/// cells and electrical FVM faces (`a`, `b`, `factor`) as sectioned meshing
/// while allocating zero cross-section metadata (`face_geom`, `x_line_faces`,
/// `y_line_faces`).
#[test]
fn sectionless_meshing_omits_section_metadata_while_preserving_electrical_faces() {
    let shapes = [rect(0, 0, 200, 20), rect(0, 20, 40, 240)];
    let cuts = [rect(10, 4, 22, 16)];
    let faces = [rect(120, 0, 150, 20)];
    let pins = [(20i128, 300i128)];

    let mut b_none = DiagonalBudget::default();
    let raw_none = meshed_raw_for_test(
        &shapes,
        MeshSize::int(16),
        3.0,
        &cuts,
        &faces,
        &pins,
        MOST_CELLS,
        LayerSections::None,
        &mut b_none,
    )
    .expect("sectionless mesh");

    let mut b_sec = DiagonalBudget::default();
    let raw_sec = meshed_raw_for_test(
        &shapes,
        MeshSize::int(16),
        3.0,
        &cuts,
        &faces,
        &pins,
        MOST_CELLS,
        LayerSections::CurrentDensity(1.0),
        &mut b_sec,
    )
    .expect("sectioned mesh");

    assert!(!raw_sec.mesh.a.is_empty());
    assert!(!raw_sec.face_geom.is_empty());
    assert!(!raw_sec.x_line_faces.is_empty());
    assert!(!raw_sec.y_line_faces.is_empty());

    assert_eq!(raw_none.mesh.cells, raw_sec.mesh.cells);
    assert_eq!(raw_none.mesh.a, raw_sec.mesh.a);
    assert_eq!(raw_none.mesh.b, raw_sec.mesh.b);
    assert_eq!(raw_none.mesh.factor, raw_sec.mesh.factor);

    assert!(raw_none.face_geom.is_empty());
    assert_eq!(raw_none.face_geom.capacity(), 0);
    assert!(raw_none.x_line_faces.is_empty());
    assert!(raw_none.y_line_faces.is_empty());

    // Long aspect-subdivided bar (exercises internal faces at high cell count)
    // also omits all section metadata under `LayerSections::None`.
    let long_bar = [rect(0, 0, 30_000, 1)];
    let mut b_bar = DiagonalBudget::default();
    let raw_bar = meshed_raw_for_test(
        &long_bar,
        MeshSize::Unbounded,
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::None,
        &mut b_bar,
    )
    .expect("sectionless long bar");
    assert_eq!(raw_bar.mesh.cells.len(), 10_000);
    assert_eq!(raw_bar.mesh.a.len(), 9_999);
    assert!(raw_bar.face_geom.is_empty());
    assert_eq!(raw_bar.face_geom.capacity(), 0);
    assert!(raw_bar.x_line_faces.is_empty());
    assert!(raw_bar.y_line_faces.is_empty());
}

/// Diagonal discovery from `PieceUnion` must consume identical `DiagonalBudget`
/// steps and refuse/accept identically across all 8 `D_4` orientations
/// (including transposition on asymmetric strip counts such as a T-shape and
/// equal-strip-count shapes with or without visible diagonals).
#[test]
fn diagonal_discovery_budget_is_d4_and_transpose_invariant() {
    let d4_rect = |r: Rect, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if op & 4 != 0 {
                *x = 16 - *x;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (16 - *y, *x);
                *x = nx;
                *y = ny;
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };

    // 1. T-shape `[1,0,3,2] ∪ [0,2,4,4]`: 2 H-strips vs 3 V-strips, 0 diagonals.
    let t_shape = [rect(1, 0, 3, 2), rect(0, 2, 4, 4)];
    // 2. Z-bend `[0,0,4,2] ∪ [2,2,6,4]`: 2 H-strips vs 3 V-strips, 1 diagonal.
    let z_shape = [rect(0, 0, 4, 2), rect(2, 2, 6, 4)];
    // 3. Asymmetric 4/3-strip piece with visible diagonals.
    let asym_4_3 = [rect(0, 0, 2, 6), rect(2, 2, 4, 8), rect(4, 4, 8, 6)];
    // 4. Asymmetric equal-strip piece (`|H| == |V| == 3`) with no opposing pairs.
    let eq_3 = [rect(0, 0, 3, 1), rect(0, 1, 1, 2), rect(0, 2, 2, 3)];
    // 5. L-shape (`|H| == |V| == 2`, 1 concave corner, 0 opposing pairs).
    let l_shape = [rect(0, 0, 2, 1), rect(0, 1, 1, 2)];
    // 6. Equal-strip piece (`|H| == |V| == 3`) with a visible diagonal.
    let eq_3_diag = [rect(0, 0, 2, 2), rect(1, 1, 3, 3)];
    // 7. Asymmetric equal-strip piece (`|H| == |V| == 4`) with opposing corners
    //    and non-trivial lockstep `D_4` canonicalization.
    let asym_eq_diag = [
        rect(0, 0, 2, 2),
        rect(1, 1, 4, 3),
        rect(3, 2, 5, 5),
        rect(4, 0, 5, 2),
    ];

    for (name, base, expect_equal_strips) in [
        ("t_shape", t_shape.as_slice(), false),
        ("z_shape", z_shape.as_slice(), false),
        ("asym_4_3", asym_4_3.as_slice(), false),
        ("eq_3", eq_3.as_slice(), true),
        ("l_shape", l_shape.as_slice(), true),
        ("eq_3_diag", eq_3_diag.as_slice(), true),
        ("asym_eq_diag", asym_eq_diag.as_slice(), false),
    ] {
        let mut baseline_steps = None;
        let mut baseline_diag_count = None;
        for op in 0..8 {
            let tr: Vec<Rect> = base.iter().map(|&r| d4_rect(r, op)).collect();
            let union = build_piece_union(&tr, &mut DiagonalBudget::default()).expect("union");
            if expect_equal_strips {
                assert_eq!(
                    union.h_strips.len(),
                    union.v_strips.len(),
                    "{name}: expected equal H/V strip counts at op={op}"
                );
            }
            let mut b = DiagonalBudget::default();
            let start = b.steps_left;
            let diags = crate::mesh::discovery::find_diagonals_from_union(
                &union,
                LayerSections::KeepAllDiagonals,
                &mut b,
            )
            .expect("discovery");
            let used = start - b.steps_left;
            match baseline_steps {
                None => {
                    baseline_steps = Some(used);
                    baseline_diag_count = Some(diags.len());
                }
                Some(exp) => {
                    assert_eq!(
                        used, exp,
                        "{name}: discovery step charge drifted at D_4 op={op}: got {used}, expected {exp}"
                    );
                    assert_eq!(
                        diags.len(),
                        baseline_diag_count.unwrap(),
                        "{name}: diagonal count drifted at D_4 op={op}"
                    );
                }
            }
        }
        // Every tight budget in `0..=exact` must produce the exact same outcome
        // (including exact refusal message and remaining counters) across all 8
        // `D_4` orientations.
        let exact = baseline_steps.unwrap();
        for cap in 0..=exact {
            let mut baseline_outcome: Option<(Result<usize, String>, usize, usize)> = None;
            for op in 0..8 {
                let tr: Vec<Rect> = base.iter().map(|&r| d4_rect(r, op)).collect();
                let union = build_piece_union(&tr, &mut DiagonalBudget::default()).expect("union");
                let mut b = DiagonalBudget {
                    steps_left: cap,
                    ..DiagonalBudget::default()
                };
                let res = crate::mesh::discovery::find_diagonals_from_union(
                    &union,
                    LayerSections::KeepAllDiagonals,
                    &mut b,
                );
                let outcome = (
                    match res {
                        Ok(d) => Ok(d.len()),
                        Err(Raised::Memory(msg)) => Err(msg),
                        Err(other) => panic!("{name}: unexpected error {other:?}"),
                    },
                    b.steps_left,
                    b.raw_diagonals_left,
                );
                if cap == exact {
                    assert!(
                        outcome.0.is_ok(),
                        "{name}: exact budget {exact} refused at op={op}: {outcome:?}"
                    );
                } else {
                    assert!(
                        outcome.0.is_err(),
                        "{name}: budget {cap} < {exact} accepted at op={op}"
                    );
                }
                match &baseline_outcome {
                    None => baseline_outcome = Some(outcome),
                    Some(exp) => assert_eq!(
                        &outcome, exp,
                        "{name}: budget={cap} outcome drifted at D_4 op={op}"
                    ),
                }
            }
        }
    }
}

#[test]
fn zero_budget_refuses_before_transpose_and_zero_area_rects_mesh_empty() {
    // 1. Zero step budget refuses cleanly in both `build_piece_union` and
    //    `find_diagonals_from_union` on opposing-corner pieces with H > V
    //    (3 H-strips vs 2 V-strips) and H == V (3 H-strips vs 3 V-strips),
    //    while non-opposing shapes (like an L-shape) return `Ok(vec![])` in
    //    zero steps even under tight budgets (e.g. 0 or 25).
    let z_v_smaller = [rect(0, 0, 2, 4), rect(2, 2, 4, 6)];
    let mut b0 = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        build_piece_union(&z_v_smaller, &mut b0),
        Err(Raised::Memory(_))
    ));
    let union_v_lt_h =
        build_piece_union(&z_v_smaller, &mut DiagonalBudget::default()).expect("z union");
    assert!(union_v_lt_h.h_strips.len() > union_v_lt_h.v_strips.len());
    let mut b1 = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        crate::mesh::discovery::find_diagonals_from_union(
            &union_v_lt_h,
            LayerSections::KeepAllDiagonals,
            &mut b1,
        ),
        Err(Raised::Memory(_))
    ));

    let eq_3_diag = [rect(0, 0, 2, 2), rect(1, 1, 3, 3)];
    let union_eq = build_piece_union(&eq_3_diag, &mut DiagonalBudget::default()).expect("eq diag");
    assert_eq!(union_eq.h_strips.len(), union_eq.v_strips.len());
    let mut b2 = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        crate::mesh::discovery::find_diagonals_from_union(
            &union_eq,
            LayerSections::KeepAllDiagonals,
            &mut b2,
        ),
        Err(Raised::Memory(_))
    ));

    let l_shape = [rect(0, 0, 2, 1), rect(0, 1, 1, 2)];
    let union_l = build_piece_union(&l_shape, &mut DiagonalBudget::default()).expect("l");
    for cap in [0usize, 25] {
        let mut bl = DiagonalBudget {
            steps_left: cap,
            ..DiagonalBudget::default()
        };
        let diags = crate::mesh::discovery::find_diagonals_from_union(
            &union_l,
            LayerSections::KeepAllDiagonals,
            &mut bl,
        )
        .expect("L-shape has no opposing concave corners");
        assert!(diags.is_empty());
        assert_eq!(bl.steps_left, cap);
    }

    // 2. Zero-width, zero-height, and empty inputs return empty 0-cell meshes
    //    in standalone `meshed()` while keeping size-before-aspect validation.
    for degenerate in [vec![rect(0, 0, 0, 10)], vec![rect(0, 0, 10, 0)], Vec::new()] {
        let m = meshed(&degenerate, MeshSize::UNIT, 3.0, &[], MOST_CELLS)
            .expect("degenerate or empty input must not panic");
        assert!(m.cells.is_empty());
        assert!(m.a.is_empty());
        assert!(m.sections.is_empty());
        assert!(matches!(
            meshed(&degenerate, MeshSize::UNIT, -1.0, &[], MOST_CELLS),
            Err(Raised::Value(ref msg)) if msg.contains("aspect")
        ));
    }
}

#[test]
fn standalone_meshed_deduplicates_and_meters_cut_attachment() {
    // 1. 4,096 duplicate copies of a full-coverage cut on a 1024 x 1024 nm
    //    square deduplicate cleanly to a single cut query and match a single
    //    cut bit-for-bit.
    let plate = [rect(0, 0, 1024, 1024)];
    let one_cut = [rect(0, 0, 1024, 1024)];
    let many_dups = vec![rect(0, 0, 1024, 1024); 4_096];
    let m_one = meshed(&plate, MeshSize::UNIT, 3.0, &one_cut, MOST_CELLS).expect("single cut");
    let m_dups = meshed(&plate, MeshSize::UNIT, 3.0, &many_dups, MOST_CELLS).expect("dup cuts");
    assert_eq!(m_dups.cells, m_one.cells);
    assert_eq!(m_dups.sections, m_one.sections);

    // 2. Distinct overlapping cuts share cumulative visit and contact limits
    //    across the standalone attachment loop and refuse with `Raised::Memory`.
    let distinct_cuts: Vec<Rect> = (0..16).map(|k| rect(k, 0, 1024, 1024)).collect();
    let mut b_hits = DiagonalBudget::default();
    let err_hits = crate::mesh::meshed_with_sections_and_limits(
        &plate,
        MeshSize::UNIT,
        3.0,
        &distinct_cuts,
        MOST_CELLS,
        true,
        &mut b_hits,
        crate::MOST_ENTRIES,
        1_000,
    )
    .expect_err("tight cut-hit cap must refuse distinct cuts");
    assert!(
        matches!(err_hits, Raised::Memory(ref msg) if msg.contains("standalone cut attachment") && msg.contains("cut-cell contacts")),
        "unexpected hit refusal: {err_hits:?}"
    );

    let mut b_visits = DiagonalBudget::default();
    let err_visits = crate::mesh::meshed_with_sections_and_limits(
        &plate,
        MeshSize::UNIT,
        3.0,
        &distinct_cuts,
        MOST_CELLS,
        true,
        &mut b_visits,
        10,
        crate::MOST_ENTRIES,
    )
    .expect_err("tight cut-visit cap must refuse before scanning cuts");
    assert!(
        matches!(err_visits, Raised::Memory(ref msg) if msg.contains("standalone cut attachment") && msg.contains("spatial visits")),
        "unexpected visit refusal: {err_visits:?}"
    );

    // 3. Reflection invariance of refusal category (`spatial visits` vs
    //    `cut-cell contacts`): an unbounded square `(0, 0, 8, 8)` with one
    //    overlapping cut and one outside cut must choose identical refusal
    //    categories before and after X-reflection at both tight visit limit 5
    //    (visits wins) and visit limit 6 (contacts wins).
    let sq_orig = [rect(0, 0, 8, 8)];
    let cuts_orig = [rect(0, 0, 8, 8), rect(-20, 0, -19, 1)];
    let sq_refl = [rect(-8, 0, 0, 8)];
    let cuts_refl = [rect(-8, 0, 0, 8), rect(19, 0, 20, 1)];
    for (v_lim, expected_kind) in [(5usize, "spatial visits"), (6usize, "cut-cell contacts")] {
        for (label, sq, cs) in [
            ("orig", &sq_orig[..], &cuts_orig[..]),
            ("refl", &sq_refl[..], &cuts_refl[..]),
        ] {
            let mut b = DiagonalBudget::default();
            let err = crate::mesh::meshed_with_sections_and_limits(
                sq,
                MeshSize::Unbounded,
                3.0,
                cs,
                MOST_CELLS,
                true,
                &mut b,
                v_lim,
                0,
            )
            .expect_err("zero contact cap or tight visit cap must refuse");
            assert!(
                matches!(err, Raised::Memory(ref msg) if msg.contains(expected_kind)),
                "{label} at v_lim={v_lim}: expected {expected_kind}, got {err:?}"
            );
        }
    }

    // 4. Top-down quadtree refinement meters `StripBvh` overlap and width
    //    queries even when a piece has zero pins or faces.
    let l_piece = [rect(0, 0, 64, 8), rect(0, 8, 8, 64)];
    let l_union = build_piece_union(&l_piece, &mut DiagonalBudget::default()).expect("L union");
    let l_features =
        build_piece_features(&l_union, &[], &[], &[], dyadic_int(4), 3, 2).expect("L features");
    let mut full_work = super::MOST_QUADTREE_NODES;
    super::build_quadtree_with_isolation_work(
        &l_union,
        &l_features,
        dyadic_int(4),
        3.0,
        MOST_CELLS,
        3,
        None,
        &mut full_work,
    )
    .expect("L quadtree succeeds");
    let top_down_spent = super::MOST_QUADTREE_NODES - full_work;
    assert!(
        top_down_spent > 10,
        "expected metered top-down StripBvh work, got {top_down_spent}"
    );
    let mut tight_work = top_down_spent - 1;
    assert!(matches!(
        super::build_quadtree_with_isolation_work(
            &l_union,
            &l_features,
            dyadic_int(4),
            3.0,
            MOST_CELLS,
            3,
            None,
            &mut tight_work,
        ),
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(tight_work, 0);

    // 5. `LocalCellBvh::count_overlapping_visits_budgeted` (inline DFS stack)
    //    matches `collect_overlapping_budgeted` remaining visit counts on both
    //    single-leaf and multi-level meshes, including exact exhaustion.
    for (piece, sz, query) in [
        (
            vec![rect(0, 0, 8, 8)],
            MeshSize::Unbounded,
            [0.0, 0.0, 8.0, 8.0],
        ),
        (
            vec![rect(0, 0, 64, 64)],
            MeshSize::int(4),
            [4.0, 4.0, 40.0, 40.0],
        ),
    ] {
        let m = meshed(&piece, sz, 3.0, &[], MOST_CELLS).expect("bvh parity mesh");
        let q = [
            m.space.world_f64_to_centered_f64(query[0], true),
            m.space.world_f64_to_centered_f64(query[1], false),
            m.space.world_f64_to_centered_f64(query[2], true),
            m.space.world_f64_to_centered_f64(query[3], false),
        ];
        let mut full_v = 100_000usize;
        let mut hits = Vec::new();
        m.cell_bvh
            .collect_overlapping_budgeted(&q, &mut hits, &mut full_v)
            .expect("full collect");
        let exact_v = 100_000 - full_v;
        let mut count_v = 100_000usize;
        assert!(
            m.cell_bvh
                .count_overlapping_visits_budgeted(&q, &mut count_v)
        );
        assert_eq!(100_000 - count_v, exact_v);
        if exact_v > 0 {
            let mut short_v = exact_v - 1;
            assert!(
                !m.cell_bvh
                    .count_overlapping_visits_budgeted(&q, &mut short_v)
            );
            assert_eq!(short_v, 0);
        }
    }
}

/// Wave-synchronous 2:1 balancing must spend identical work and produce
/// identical accept/refuse decisions across all 8 `D_4` symmetries even when
/// only one of four fine leaves along a coarse neighbor's edge crosses `U`.
#[test]
fn balance_2_to_1_budget_is_d4_invariant_on_partially_crossing_coarse_edge() {
    let d4_rect = |r: Rect, op: u8| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if (op & 4) != 0 {
                *x = 8 - *x;
            }
            for _ in 0..(op & 3) {
                (*x, *y) = (8 - *y, *x);
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let d4_key = |(d, gx, gy): super::QtKey, op: u8| -> super::QtKey {
        let n = 1u128 << d;
        let (mut x, mut y) = (gx, gy);
        if (op & 4) != 0 {
            x = n - 1 - x;
        }
        for _ in 0..(op & 3) {
            (x, y) = (n - 1 - y, x);
        }
        (d, x, y)
    };

    let base_rects = [rect(0, 0, 4, 4), rect(4, 0, 8, 1), rect(0, 4, 1, 8)];
    let mut base_leaves: Vec<super::QtKey> = Vec::new();
    for gx in 0..4u128 {
        for gy in 0..4u128 {
            base_leaves.push((3, gx, gy));
        }
    }
    base_leaves.push((1, 1, 0));
    base_leaves.push((1, 0, 1));

    let make_case = |op: u8| {
        let tr: Vec<Rect> = base_rects.iter().map(|&r| d4_rect(r, op)).collect();
        let union = build_piece_union(&tr, &mut DiagonalBudget::default()).expect("union");
        let features =
            build_piece_features(&union, &[], &[], &[], dyadic_int(1), 3, tr.len()).expect("feat");
        let frame =
            super::QuadtreeFrame::new(union.bound, dyadic_int(1).unwrap(), 3, None).expect("frame");
        let mut leaves: Vec<super::QtKey> = base_leaves.iter().map(|&k| d4_key(k, op)).collect();
        leaves.sort_unstable();
        (frame, features, leaves)
    };

    let (frame0, feat0, leaves0) = make_case(0);
    let mut full_work = super::MOST_QUADTREE_NODES;
    let mut alloc0 = leaves0.len();
    let balanced0 =
        super::balance_2_to_1(&frame0, leaves0, &feat0, &mut alloc0, &mut full_work).expect("bal");
    let exact = super::MOST_QUADTREE_NODES - full_work;
    assert!(exact > 0);
    assert!(balanced0.len() > base_leaves.len());

    for cap in 0..=exact {
        let mut baseline: Option<(Result<usize, String>, usize)> = None;
        for op in 0..8u8 {
            let (frame, feat, leaves) = make_case(op);
            let mut work = cap;
            let mut alloc = leaves.len();
            let res = super::balance_2_to_1(&frame, leaves, &feat, &mut alloc, &mut work);
            let key = (
                res.as_ref().map(Vec::len).map_err(|e| format!("{e:?}")),
                work,
            );
            if cap == exact {
                assert!(key.0.is_ok(), "exact cap {exact} refused at op={op}");
            } else {
                assert!(key.0.is_err(), "cap {cap} < {exact} accepted at op={op}");
            }
            match &baseline {
                None => baseline = Some(key),
                Some(exp) => assert_eq!(
                    &key, exp,
                    "balance_2_to_1 outcome drifted at cap={cap}, op={op}"
                ),
            }
        }
    }

    // With zero remaining node capacity, balancing refuses before reserving
    // any split-child buffer.
    let (frame_full, feat_full, leaves_full) = make_case(0);
    let mut work_full = super::MOST_QUADTREE_NODES;
    let mut alloc_full = super::MOST_QUADTREE_NODES;
    assert!(matches!(
        super::balance_2_to_1(
            &frame_full,
            leaves_full,
            &feat_full,
            &mut alloc_full,
            &mut work_full,
        ),
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::QuadtreeNodes { .. }
        ))
    ));

    // A complete uniform depth-2 `4 × 4` leaf grid must refuse immediately at
    // `work_left = 0` before building `leaf_set` or scanning neighbors.
    let sq = [rect(0, 0, 4, 4)];
    let sq_union = build_piece_union(&sq, &mut DiagonalBudget::default()).expect("sq union");
    let sq_feat =
        build_piece_features(&sq_union, &[], &[], &[], dyadic_int(1), 3, 1).expect("sq feat");
    let sq_frame =
        super::QuadtreeFrame::new(sq_union.bound, dyadic_int(1).unwrap(), 3, None).expect("frame");
    let uniform_d2: Vec<super::QtKey> = (0..4u128)
        .flat_map(|gx| (0..4u128).map(move |gy| (2, gx, gy)))
        .collect();
    let mut zero_work = 0usize;
    let mut alloc_u = uniform_d2.len();
    assert!(matches!(
        super::balance_2_to_1(
            &sq_frame,
            uniform_d2,
            &sq_feat,
            &mut alloc_u,
            &mut zero_work
        ),
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(zero_work, 0);
}

/// Bucketed leaf clipping must charge work spent by failed retry attempts
/// against the bucket's remaining budget so total executed work never exceeds
/// the caller's budget, while staying `D_4`-invariant across mirrored leaves.
#[test]
fn clip_leaf_bucket_charges_failed_attempt_work_and_stays_d4_invariant() {
    let rect_piece = [rect(0, 0, 16, 8)];
    let face_left = [rect(1, 1, 7, 7), rect(2, 2, 6, 6), rect(3, 3, 5, 5)];
    let face_right = [rect(9, 1, 15, 7), rect(10, 2, 14, 6), rect(11, 3, 13, 5)];
    let union = build_piece_union(&rect_piece, &mut DiagonalBudget::default()).expect("union");
    let feat_left =
        build_piece_features(&union, &[], &face_left, &[], dyadic_int(8), 3, 1).expect("feat L");
    let feat_right =
        build_piece_features(&union, &[], &face_right, &[], dyadic_int(8), 3, 1).expect("feat R");

    let space = super::CoordSpace::new_exact(union.bound, 1);
    let sh = space.scale_shift;
    let leaf_l = [0, 0, 8i128 << sh, 8i128 << sh];
    let leaf_r = [8i128 << sh, 0, 16i128 << sh, 8i128 << sh];

    // Measure individual single-leaf clipping costs (raw clip + streamed
    // aspect-division count and plan materialization).
    let single_leaf_cost_and_subs =
        |leaf: [i128; 4], feat: &super::PieceFeatures| -> (usize, usize) {
            let mut w = crate::mesh::clip::MOST_CLIP_WORK;
            let subs = crate::mesh::clip::clip_leaf_exact_subrects_for_test(
                leaf,
                sh,
                feat,
                true,
                Some(1024),
                &mut w,
            )
            .expect("single leaf clip");
            let n_subs = subs.len();
            ((crate::mesh::clip::MOST_CLIP_WORK - w) + 2 * n_subs, n_subs)
        };
    let (c_expensive, subs_l) = single_leaf_cost_and_subs(leaf_l, &feat_left);
    let (c_cheap, subs_r) = single_leaf_cost_and_subs(leaf_r, &feat_left);
    assert!(
        c_expensive > c_cheap,
        "expected left leaf ({c_expensive}) to cost more than right leaf ({c_cheap})"
    );

    let qt = super::BuiltQuadtree {
        space,
        h_fine: dyadic_int(8),
        aspect: 3.0,
        leaves: vec![leaf_l, leaf_r],
        odd_pin_x_flanks: Vec::new(),
        odd_pin_y_flanks: Vec::new(),
    };
    let order_cost = super::sort_step_cost(2).max(2);
    // Giving `order_cost + c_cheap + c_expensive` fails the expensive leaf on
    // pass 1 (share = (c_cheap + c_expensive) / 2 < c_expensive); because pass
    // 1's failed share is deducted, total work cannot overspend via retry.
    let tight_budget = order_cost + c_cheap + c_expensive;
    let mut w_tight = tight_budget;
    assert!(
        matches!(
            crate::mesh::clip::clip_and_build_mesh_with_work(
                &qt,
                &feat_left,
                1024,
                false,
                &mut w_tight,
            ),
            Err(crate::mesh::MeshError::Memory(
                crate::mesh::MeshMemoryError::ClipWork { .. }
            ))
        ),
        "bucket must refuse rather than discarding failed attempt work and overspending"
    );
    assert_eq!(w_tight, 0);

    // Passing budget and remaining work match bit-for-bit across mirrored faces.
    let subs_total = subs_l + subs_r;
    let generous = order_cost + 2 * c_expensive + 100_000;
    let (mut wl, mut wr) = (generous, generous);
    let clipped_l =
        crate::mesh::clip::clip_and_build_mesh_with_work(&qt, &feat_left, 1024, false, &mut wl)
            .expect("left generous");
    let clipped_r =
        crate::mesh::clip::clip_and_build_mesh_with_work(&qt, &feat_right, 1024, false, &mut wr)
            .expect("right generous");
    assert_eq!(clipped_l.mesh.cells.len(), clipped_r.mesh.cells.len());
    let emit_cost =
        crate::mesh::clip::mesh_emission_work_cost(clipped_l.mesh.cells.len(), subs_total);
    let pack_cost = qt.leaves.len() + subs_total;
    assert_eq!(wl, wr);
    assert_eq!(
        generous - wl,
        order_cost + c_cheap + c_expensive + pack_cost + emit_cost
    );
}

/// Feature preparation must charge range-index construction and critical-axis
/// sorting to `work_left`, and `BoundaryBvh::any_query_work_bound` must cover
/// endpoint and perpendicular binary searches even on a single-segment level.
#[test]
fn build_piece_features_meters_range_index_setup_and_query_bounds() {
    let plate = [rect(0, 0, 1000, 1000)];
    let union = build_piece_union(&plate, &mut DiagonalBudget::default()).expect("plate union");
    let n = 32usize;
    let faces: Vec<Rect> = (0..n as i64)
        .map(|k| rect(10 + k * 20, 10 + k * 20, 20 + k * 20, 20 + k * 20))
        .collect();
    // Exact work spent by setup (`symmetric_bvh_build_steps(1) * 2 + 4 = 10`)
    // plus face filtering + strip overlap queries alone leaves 0 work before
    // range-index setup.
    let mut work = 10 + 3 * n + super::sort_step_cost(n);
    let mut slots = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    let res = super::build_piece_features_with_budgets(
        &union,
        &[],
        &faces,
        &[],
        dyadic_int(10),
        3,
        1,
        &mut work,
        &mut slots,
    );
    assert!(
        matches!(
            res,
            Err(crate::mesh::MeshError::Memory(
                crate::mesh::MeshMemoryError::FeatureWork { .. }
            ))
        ),
        "feature setup must refuse before unpaid range-index construction and sorting"
    );
    assert_eq!(work, 0);

    // Single-segment level query work bound strictly dominates 2 endpoint
    // searches + 1 canonical node + 1 perpendicular search (>= 4).
    let mut b_slots = 1024usize;
    let bvh = crate::mesh::strip_bvh::BoundaryBvh::build_merged_budgeted(
        vec![(10, 0, 100)],
        &mut b_slots,
    )
    .expect("1-seg bvh");
    assert!(
        bvh.any_query_work_bound(1) >= 4,
        "1-segment level bound must dominate endpoint + perpendicular searches, got {}",
        bvh.any_query_work_bound(1)
    );

    // A 1-segment boundary miss executes two endpoint binary searches, so
    // `work_left = 1` must refuse before probing while `work_left = 2` fits.
    let mut miss_out = Vec::new();
    let mut miss_w1 = 1usize;
    assert!(
        !bvh.collect_vertical_in_scaled_budgeted(0, 0, 4, 5, 0, &mut miss_out, &mut miss_w1),
        "1-segment miss must refuse with work_left=1 before running two endpoint searches"
    );
    assert_eq!(miss_w1, 0);
    let mut miss_w2 = 2usize;
    assert!(bvh.collect_vertical_in_scaled_budgeted(0, 0, 4, 5, 0, &mut miss_out, &mut miss_w2));
    assert!(miss_out.is_empty());
    assert_eq!(miss_w2, 0);

    // Bottom-up O(N log N) merge construction in `BoundaryBvh` preserves exact
    // perpendicular ordering on arbitrarily permuted segment coordinates.
    let mut perm_segs = Vec::new();
    for k in 0..64i128 {
        let perp_lo = ((k * 37 + 13) % 64) * 10;
        perm_segs.push((k * 10, perp_lo, perp_lo + 5));
    }
    let mut perm_slots = 100_000usize;
    let mut perm_work = 100_000usize;
    let (v_perm, _) = crate::mesh::strip_bvh::BoundaryBvh::build_merged_pair_budgeted(
        perm_segs.clone(),
        Vec::new(),
        &mut perm_slots,
        &mut perm_work,
    )
    .expect("permuted bvh");
    for &(at, lo, hi) in &perm_segs {
        let mut out = Vec::new();
        let mut w = 10_000usize;
        assert!(v_perm.collect_vertical_in_scaled_budgeted(
            at - 1,
            lo,
            at + 1,
            hi,
            0,
            &mut out,
            &mut w
        ));
        assert_eq!(out, vec![at]);
        assert!(v_perm.any_vertical_in_scaled(at - 1, lo, at + 1, hi, 1, 0));
    }
}

/// Lockstep `D_4` canonicalization must charge `O(log E)` run-boundary probe
/// work before scanning any collinear run (so a vertical spine with `N`
/// symmetric bars refuses a 4-step budget immediately) and stay `D_4`-invariant.
#[test]
fn canonical_symmetry_meters_run_boundary_probes_on_long_collinear_runs() {
    let n = 64i64;
    let mut spine = vec![rect(10, 0, 20, 20 * n)];
    for k in 0..n {
        let y0 = 20 * k + 5;
        spine.push(rect(0, y0, 30, y0 + 5));
    }
    let union = build_piece_union(&spine, &mut DiagonalBudget::default()).expect("spine union");
    // Four non-transposed candidates tie on primary key, and outer `x = 0` /
    // `x = 30` each hold `n` collinear segments. Four steps cannot cover the
    // initial run-boundary probes and must refuse before scanning.
    let mut b4 = DiagonalBudget {
        steps_left: 4,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        crate::mesh::discovery::find_diagonals_from_union(
            &union,
            LayerSections::KeepAllDiagonals,
            &mut b4,
        ),
        Err(Raised::Memory(_))
    ));
    let mut full = DiagonalBudget::default();
    let start = full.steps_left;
    let d0 = crate::mesh::discovery::find_diagonals_from_union(
        &union,
        LayerSections::KeepAllDiagonals,
        &mut full,
    )
    .expect("spine discovery");
    let spent0 = start - full.steps_left;
    let refl: Vec<Rect> = spine
        .iter()
        .map(|r| rect(30 - r.x1, 20 * n - r.y1, 30 - r.x0, 20 * n - r.y0))
        .collect();
    let u_refl = build_piece_union(&refl, &mut DiagonalBudget::default()).expect("refl union");
    let mut full_r = DiagonalBudget::default();
    let dr = crate::mesh::discovery::find_diagonals_from_union(
        &u_refl,
        LayerSections::KeepAllDiagonals,
        &mut full_r,
    )
    .expect("refl discovery");
    assert_eq!(d0.len(), dr.len());
    assert_eq!(start - full_r.steps_left, spent0);
}

/// Exact `U384` strip cell lower bound must agree bit-for-bit across all 8
/// `D_4` symmetries (including 180° rotation) right at `2^53` cells where
/// naive `f64` summation rounds differently in forward vs reversed strip order.
#[test]
fn strip_cell_lower_bound_is_d4_invariant_past_2_to_53() {
    let w = 1i64 << 30;
    let h = 1i64 << 29;
    let base = [
        rect(0, 0, w, h),
        rect(w - 1, h, w, h + 1),
        rect(w, h - 1, w + 1, h),
    ];
    let d4_rect = |r: Rect, op: u8| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if (op & 4) != 0 {
                *x = -*x;
            }
            for _ in 0..(op & 3) {
                (*x, *y) = (-*y, *x);
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let dyadic = dyadic_int(1).unwrap();
    let most = 1usize << 53;
    let most_u384 = crate::exact::U384::from_u64(most as u64);
    let mut baseline: Option<Option<crate::exact::U384>> = None;
    for op in 0..8u8 {
        let tr: Vec<Rect> = base.iter().map(|&r| d4_rect(r, op)).collect();
        let union = build_piece_union(&tr, &mut DiagonalBudget::default()).expect("union");
        let got = super::strip_cell_lower_bound_exceeds(&union, dyadic, 3, most);
        assert!(
            matches!(got, Some(v) if v > most_u384),
            "op={op}: exact bound 2^53 + 1 + 1/64 must exceed 2^53, got {got:?}"
        );
        match baseline {
            None => baseline = Some(got),
            Some(exp) => assert_eq!(got, exp, "op={op}: lower bound drifted across D_4"),
        }
    }

    // Exact integer `div_ceil` avoids overstating the reported lower bound when
    // `lhs` exceeds 53 bits before division: `96 × (24 × (2^51 - 2))` at
    // `h_fine = 3`, `K = 3` has exact bound `2^53 - 8` (not `2^53 - 7`).
    let exact_h = 24i64 * ((1i64 << 51) - 2);
    let tall = [rect(0, 0, 96, exact_h)];
    let tall_union = build_piece_union(&tall, &mut DiagonalBudget::default()).expect("tall union");
    let expected_lb = crate::exact::U384::from_u64((1u64 << 53) - 8);
    let cap = (1usize << 53) - 9;
    let got_lb = super::strip_cell_lower_bound_exceeds(&tall_union, dyadic_int(3).unwrap(), 3, cap);
    assert_eq!(got_lb, Some(expected_lb));
}

/// Unbounded (`MeshSize::Unbounded`) multi-pin bisection must check the
/// combined post-split cell count before reserving the replacement buffer,
/// reporting the exact same over-cap count under X-reflection.
#[test]
fn unbounded_pin_bisection_cell_refusal_is_reflection_invariant() {
    let orig = [rect(0, 0, 1, 2), rect(1, 0, 4, 1)];
    let pins_orig: Vec<(i128, i128)> = vec![(0, 1), (1, 1), (3, 1), (4, 1)];
    let refl: Vec<Rect> = orig
        .iter()
        .map(|r| rect(4 - r.x1, r.y0, 4 - r.x0, r.y1))
        .collect();
    let pins_refl: Vec<(i128, i128)> = pins_orig.iter().map(|&(x2, y2)| (8 - x2, y2)).collect();

    let run = |rects: &[Rect], pins: &[(i128, i128)]| {
        let union = build_piece_union(rects, &mut DiagonalBudget::default()).expect("union");
        let feat =
            build_piece_features(&union, &[], &[], pins, None, 3, rects.len()).expect("feat");
        match super::build_quadtree(&union, &feat, None, 3.0, 3, 3, None) {
            Err(crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::Cells {
                most,
                counted,
                leaves,
                ..
            })) => (most, counted, leaves),
            Err(other) => panic!("expected Cells refusal, got {other:?}"),
            Ok(_) => panic!("expected Cells refusal, got Ok"),
        }
    };
    let res_orig = run(&orig, &pins_orig);
    let res_refl = run(&refl, &pins_refl);
    assert_eq!(res_orig, (3, crate::mesh::CellCount::from_usize(7), 7));
    assert_eq!(res_orig, res_refl);
}

/// Sparse hits distributed across a 256-segment `BoundaryBvh` level pop pruned
/// siblings alongside active internal ancestors (`255` `hi_tree` pops for `32`
/// evenly spaced hits); `collect_vertical_in_scaled_budgeted` must charge
/// enough work to cover every popped node and remain invariant under reflection.
#[test]
fn boundary_bvh_sparse_hit_collection_covers_pruned_siblings() {
    let build = |reflect: bool| {
        let segs: Vec<(i128, i128, i128)> = (0..256i128)
            .map(|i| {
                let x = if reflect { 255 - i } else { i };
                let hi = if i % 8 == 0 { 257 } else { 256 };
                (x, i, hi)
            })
            .collect();
        let mut slots = 100_000usize;
        let mut build_work = 100_000usize;
        let (v_bvh, _) = crate::mesh::strip_bvh::BoundaryBvh::build_merged_pair_budgeted(
            segs,
            Vec::new(),
            &mut slots,
            &mut build_work,
        )
        .expect("build sparse-hit bvh");
        v_bvh
    };
    let v_orig = build(false);
    let v_refl = build(true);

    let mut out_orig = Vec::new();
    let mut work_orig = 10_000usize;
    assert!(v_orig.collect_vertical_in_scaled_budgeted(
        -1,
        256,
        256,
        257,
        0,
        &mut out_orig,
        &mut work_orig,
    ));
    let spent_orig = 10_000 - work_orig;
    assert_eq!(out_orig.len(), 32);
    assert!(
        spent_orig >= 283,
        "expected >= 283 charged steps covering 255 hi_tree pops + searches, got {spent_orig}"
    );

    let mut out_refl = Vec::new();
    let mut work_refl = 10_000usize;
    assert!(v_refl.collect_vertical_in_scaled_budgeted(
        -1,
        256,
        256,
        257,
        0,
        &mut out_refl,
        &mut work_refl,
    ));
    let spent_refl = 10_000 - work_refl;
    assert_eq!(out_refl.len(), 32);
    assert_eq!(spent_orig, spent_refl);

    // Budget below the 255 popped nodes must refuse cleanly.
    let mut tight_out = Vec::new();
    let mut tight_work = 254usize;
    assert!(
        !v_orig.collect_vertical_in_scaled_budgeted(
            -1,
            256,
            256,
            257,
            0,
            &mut tight_out,
            &mut tight_work,
        ),
        "254 work units must refuse 255-pop sparse-hit collection"
    );
    assert_eq!(tight_work, 0);

    // Prefix-boundary straddling single hit (`k = 255`, leaf 0 hits and leaf
    // 255 has `lo = 255 >= qy1` with high `hi = 256 > qy0`) pops 31 `hi_tree`
    // nodes plus 28 search steps (59 total ops) and must be fully covered.
    let straddle_segs: Vec<(i128, i128, i128)> = (0..256i128)
        .map(|i| {
            if i == 0 || i == 255 {
                (i, i, 256)
            } else {
                (i, i.min(253), 254)
            }
        })
        .collect();
    let mut s_slots = 100_000usize;
    let mut s_build = 100_000usize;
    let (v_straddle, _) = crate::mesh::strip_bvh::BoundaryBvh::build_merged_pair_budgeted(
        straddle_segs,
        Vec::new(),
        &mut s_slots,
        &mut s_build,
    )
    .expect("straddle bvh");
    let mut s_out = Vec::new();
    let mut s_work = 10_000usize;
    assert!(v_straddle.collect_vertical_in_scaled_budgeted(
        -1,
        254,
        256,
        255,
        0,
        &mut s_out,
        &mut s_work,
    ));
    let s_spent = 10_000 - s_work;
    assert_eq!(s_out, vec![0]);
    assert!(
        s_spent >= 59,
        "expected >= 59 charged steps covering 31 straddle pops + 28 search ops, got {s_spent}"
    );

    // Zero-hit 2-segment query: 4 endpoint comparisons + 1 canonical pop +
    // 2 perpendicular partition comparisons + 1 prefix-max check = 8 ops;
    // 7 work units must refuse and 8 must succeed with 0 left.
    let mut z_slots = 1_000usize;
    let mut z_build = 1_000usize;
    let (v_zero, _) = crate::mesh::strip_bvh::BoundaryBvh::build_merged_pair_budgeted(
        vec![(1, 0, 1), (2, 0, 1)],
        Vec::new(),
        &mut z_slots,
        &mut z_build,
    )
    .expect("zero-hit bvh");
    let mut z_out = Vec::new();
    let mut z_work7 = 7usize;
    assert!(
        !v_zero.collect_vertical_in_scaled_budgeted(0, 2, 2, 3, 0, &mut z_out, &mut z_work7),
        "7 work units must refuse 8-op zero-hit query"
    );
    assert_eq!(z_work7, 0);
    let mut z_work8 = 8usize;
    assert!(
        v_zero.collect_vertical_in_scaled_budgeted(0, 2, 2, 3, 0, &mut z_out, &mut z_work8),
        "8 work units must cover zero-hit query including prefix-max check"
    );
    assert_eq!(z_work8, 0);
    assert!(z_out.is_empty());
}

/// `refine_pin_exit_leaves` must gate allocation on remaining work and node
/// budgets rather than reserving `leaves.len() + 4 * pins.len()` up front.
#[test]
fn refine_pin_exit_leaves_gates_reservation_on_budgets() {
    let piece = [rect(0, 0, 8, 8)];
    let union = build_piece_union(&piece, &mut DiagonalBudget::default()).expect("union");
    let pins: Vec<(i128, i128)> = (0..4096i128).map(|i| (1, i % 16)).collect();
    let features =
        build_piece_features(&union, &[], &[], &pins, dyadic_int(2), 3, 1).expect("features");
    let mut frame =
        super::QuadtreeFrame::new(union.bound, dyadic_int(2).expect("d"), 3, None).expect("frame");
    assert!(frame.root_depth >= 1);
    let one_root_leaf = vec![(frame.root_depth, 0u128, 0u128)];

    // Zero work left refuses immediately before allocating `out`.
    let one_clone = one_root_leaf.clone();
    let mut allocated_zero_work = super::MOST_QUADTREE_NODES;
    let mut work_zero = 0usize;
    let (res_zero_work, held_zero_work) = crate::tests::peak_of(|| {
        super::refine_pin_exit_leaves(
            &mut frame,
            one_clone,
            &features,
            &mut allocated_zero_work,
            &mut work_zero,
        )
    });
    assert!(matches!(
        res_zero_work,
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert!(
        held_zero_work < 4096,
        "zero-work pin-exit refinement reserved {held_zero_work} bytes for 1 leaf"
    );

    // Ample work but zero remaining node capacity refuses without reserving
    // `4 * pins.len()` slots.
    let mut allocated_full = super::MOST_QUADTREE_NODES;
    let mut work_ample = 100_000usize;
    let (res_full_nodes, held_full_nodes) = crate::tests::peak_of(|| {
        super::refine_pin_exit_leaves(
            &mut frame,
            one_root_leaf,
            &features,
            &mut allocated_full,
            &mut work_ample,
        )
    });
    assert!(matches!(
        res_full_nodes,
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::QuadtreeNodes { .. }
        ))
    ));
    // Only `hit` (4096 `usize` = 32 KiB) and 1-leaf `out`/`to_refine` may allocate;
    // reserving `4 * 4096 * size_of::<QtKey>()` would add ~640 KiB on top.
    assert!(
        held_full_nodes < 128 << 10,
        "full-node pin-exit refinement over-reserved {held_full_nodes} bytes"
    );

    // N = 1024 leaves (1023 non-root + 1 root) with only 1 work unit left must
    // refuse before scanning all N leaves or allocating an N-element `out`.
    let mut many_leaves: Vec<super::QtKey> = (0..1023u128).map(|i| (0u32, i, 0u128)).collect();
    many_leaves.push((frame.root_depth, 0, 0));
    let many_for_scan = many_leaves.clone();
    let mut alloc_scan = 0usize;
    let mut work_one = 1usize;
    let (res_scan, held_scan) = crate::tests::peak_of(|| {
        super::refine_pin_exit_leaves(
            &mut frame,
            many_for_scan,
            &features,
            &mut alloc_scan,
            &mut work_one,
        )
    });
    assert!(matches!(
        res_scan,
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(work_one, 0);
    assert!(
        held_scan < 4096,
        "1-work pin-exit refinement allocated {held_scan} bytes on 1024-leaf input"
    );

    // With rem_nodes = 4 on N = 1024 leaves (1 root leaf refining into 4
    // children), `reserve_exact` must grow `out` capacity to exact 1027 rather
    // than doubling to 2048.
    let mut alloc_rem4 = super::MOST_QUADTREE_NODES - 4;
    let mut work_rem4 = 100_000usize;
    let out_rem4 = super::refine_pin_exit_leaves(
        &mut frame,
        many_leaves,
        &features,
        &mut alloc_rem4,
        &mut work_rem4,
    )
    .expect("rem_nodes=4 succeeds");
    assert_eq!(out_rem4.len(), 1027);
    assert_eq!(
        out_rem4.capacity(),
        1027,
        "reserve_exact must not double capacity past exact headroom"
    );

    // 1 coarse leaf + 1 fine leaf whose pin query misses + a pin elsewhere:
    // Pass 1 scan (2) + Pass 2 copy/inspection (2) + 1 pin query (1) = 5 work
    // units; 3 or 4 units must refuse before allocating `out`, and 5 succeeds
    // with 0 remaining.
    let miss_pin = [(15i128, 15i128)];
    let miss_features =
        build_piece_features(&union, &[], &[], &miss_pin, dyadic_int(2), 3, 1).expect("miss feat");
    let two_leaves: Vec<super::QtKey> = vec![(0u32, 0u128, 0u128), (frame.root_depth, 0, 0)];
    for cap in [3usize, 4] {
        let mut alloc = 0usize;
        let mut w = cap;
        let input = two_leaves.clone();
        let (res, held) = crate::tests::peak_of(|| {
            super::refine_pin_exit_leaves(&mut frame, input, &miss_features, &mut alloc, &mut w)
        });
        assert!(
            matches!(
                res,
                Err(crate::mesh::MeshError::Memory(
                    crate::mesh::MeshMemoryError::RefinementWork { .. }
                ))
            ),
            "cap={cap} must refuse 2-pass + 1-probe pin-exit refinement"
        );
        assert_eq!(w, 0);
        assert!(
            held < 4096,
            "cap={cap} allocated {held} bytes before refusing second pass"
        );
    }
    let mut alloc5 = 0usize;
    let mut w5 = 5usize;
    let ok5 =
        super::refine_pin_exit_leaves(&mut frame, two_leaves, &miss_features, &mut alloc5, &mut w5)
            .expect("5 work units cover both passes and 1 missing pin query");
    assert_eq!(ok5.len(), 2);
    assert_eq!(w5, 0);
}

/// Pre-allocation strip cell lower bounds past `2^53` must preserve the exact
/// integer bound in `MeshMemoryError::Cells` rather than rounding via `f64`
/// (`2^53 + 1` must report exact `9007199254740993`, not `9007199254740994`).
#[test]
fn strip_cell_lower_bound_preserves_exact_integer_past_2_to_53() {
    let target: u64 = (1u64 << 53) + 1;
    let piece = [rect(0, 0, 1, target as i64)];
    let union = build_piece_union(&piece, &mut DiagonalBudget::default()).expect("union");
    let dyadic = dyadic_int(1).expect("unit dyadic");
    let lb = super::strip_cell_lower_bound_exceeds(&union, dyadic, 3, (1u64 << 53) as usize)
        .expect("strip lower bound must exceed 2^53");
    assert_eq!(lb, crate::exact::U384::from_u64(target));
    assert_eq!(lb.to_decimal_string(), "9007199254740993");

    let count = crate::mesh::CellCount::from_u384(lb);
    assert!(count.exceeds_usize((1u64 << 53) as usize));
    assert!(!count.exceeds_usize(target as usize));
    assert_eq!(count.format(), "9007199254740993");
    assert_eq!(count.add_usize(7).format(), "9007199254741000");

    // Verify large multi-limb U384 decimal formatting above u128::MAX.
    let big = crate::exact::U384::from_u128(1u128 << 100)
        .mul(crate::exact::U384::from_u128(1u128 << 100));
    // 2^200 = 1606938044258990275541962092341162602522202993782792835301376
    assert_eq!(
        big.to_decimal_string(),
        "1606938044258990275541962092341162602522202993782792835301376"
    );
}

/// Orthogonal cross-section extraction must preserve exact `Steps` vs `Faces`
/// refusal precedence, error message, and remaining counters across all 8 `D_4`
/// orientations (including transposition) on both metal and `poly` layers.
#[test]
fn ortho_budget_precedence_is_d4_invariant_under_transposition() {
    let base = [rect(0, 0, 4, 6)];
    let d4_rect = |r: Rect, op: u8| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if (op & 4) != 0 {
                *x = -*x;
            }
            for _ in 0..(op & 3) {
                (*x, *y) = (-*y, *x);
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let empty_set = std::collections::HashSet::new();
    let empty_pins = HashMap::new();

    for poly_mw in [None, Some(1.0)] {
        // Measure exact step and face counts on op = 0.
        let run = |op: u8, steps: usize, faces: usize| -> (Result<usize, String>, usize, usize) {
            let tr: Vec<Rect> = base.iter().map(|&r| d4_rect(r, op)).collect();
            let raw = meshed_raw_for_test(
                &tr,
                MeshSize::int(2),
                3.0,
                &[],
                &[],
                &[],
                MOST_CELLS,
                LayerSections::KeepAllDiagonals,
                &mut DiagonalBudget::default(),
            )
            .expect("raw");
            let graph = RootGraph::build(
                &raw.mesh,
                0,
                &mut |n| n,
                &empty_set,
                &empty_pins,
                &empty_set,
            );
            let mut ob = OrthoBudget {
                steps_left: steps,
                faces_left: faces,
            };
            let res = crate::mesh::ortho::extract_ortho_sections(
                &raw.mesh,
                &raw.face_geom,
                &raw.x_line_faces,
                &raw.y_line_faces,
                &graph,
                &[],
                &raw.features,
                &raw.odd_pin_x_flanks,
                &raw.odd_pin_y_flanks,
                0,
                poly_mw,
                &mut ob,
            )
            .map(|e| e.sections.len())
            .map_err(|e| format!("{e:?}"));
            (res, ob.steps_left, ob.faces_left)
        };
        let (ok0, rem_s, rem_f) = run(
            0,
            crate::mesh::MOST_ORTHO_STEPS,
            crate::mesh::MOST_SECTION_FACES,
        );
        assert!(ok0.is_ok(), "poly_mw={poly_mw:?}: {ok0:?}");
        let exact_steps = crate::mesh::MOST_ORTHO_STEPS - rem_s;
        let exact_faces = crate::mesh::MOST_SECTION_FACES - rem_f;

        for (steps, faces) in [
            (0usize, 2usize),
            (exact_steps.saturating_sub(1), 2),
            (exact_steps, 2),
            (exact_steps, exact_faces.saturating_sub(1)),
            (exact_steps, exact_faces),
        ] {
            let expected = run(0, steps, faces);
            for op in 1..8u8 {
                assert_eq!(
                    run(op, steps, faces),
                    expected,
                    "poly_mw={poly_mw:?} steps={steps} faces={faces} drifted at D_4 op={op}"
                );
            }
        }
    }
}

/// Leaf clipping must charge strip-to-grid endpoint lookups and sorting before
/// allocating strip buffers or reporting a single-strip cell refusal, and
/// `clip_leaf_bucket` must drop retained leaf plans once combined bucket cells
/// exceed the shared cell cap.
#[test]
fn leaf_clipping_charges_strip_prep_and_bucket_caps_retained_plans() {
    // 1. 3 x 3 square leaf with middle face [1, 0, 2, 3], no pins, max_subrects = 1:
    //    sweep work budgets from 0..=200 and verify Work refusal always precedes
    //    Cells(3) whenever remaining work cannot pay for strip endpoint lookups.
    let piece = [rect(0, 0, 3, 3)];
    let face = [rect(1, 0, 2, 3)];
    let union = build_piece_union(&piece, &mut DiagonalBudget::default()).expect("union");
    let features =
        build_piece_features(&union, &[], &face, &[], dyadic_int(3), 3, 1).expect("features");
    assert_eq!(features.h_bvh.len(), 1);
    assert_eq!(features.v_bvh.len(), 1);
    let sh = 2u32;
    let q = [0i128, 0, 3i128 << sh, 3i128 << sh];

    // Measure work consumed by grid-line collection + both 1-strip BVH queries alone.
    let mut full_work = 10_000usize;
    let full_res = crate::mesh::clip::clip_leaf_exact_subrects_for_test(
        q,
        sh,
        &features,
        false,
        Some(1),
        &mut full_work,
    );
    assert_eq!(full_res, Err(crate::mesh::clip::ClipLimit::Cells(3)));
    let exact_to_cells = 10_000 - full_work;

    // One unit below `exact_to_cells` must refuse with Work (before strip lookups/alloc).
    let mut tight_work = exact_to_cells - 1;
    let tight_res = crate::mesh::clip::clip_leaf_exact_subrects_for_test(
        q,
        sh,
        &features,
        false,
        Some(1),
        &mut tight_work,
    );
    assert_eq!(tight_res, Err(crate::mesh::clip::ClipLimit::Work));
    assert_eq!(tight_work, 0);

    // 2. Four symmetric 1-cell leaves in one bucket with `most = 1`: must report
    //    Cells(4) while retaining 0 over-cap plans in `per_leaf`.
    let sq4 = [rect(0, 0, 4, 4)];
    let sq4_union = build_piece_union(&sq4, &mut DiagonalBudget::default()).expect("sq4 union");
    let sq4_feat =
        build_piece_features(&sq4_union, &[], &[], &[], dyadic_int(2), 3, 1).expect("sq4 feat");
    let qt = build_quadtree(&sq4_union, &sq4_feat, dyadic_int(2), 3.0, 100, 3, None).expect("qt");
    assert_eq!(qt.leaves.len(), 4);
    let bucket: Vec<usize> = (0..qt.leaves.len()).collect();
    let mut b_work = 100_000usize;
    let (res, retained) = crate::mesh::clip::clip_leaf_bucket_retained_len_for_test(
        &bucket,
        &qt,
        &sq4_feat,
        1,
        &mut b_work,
    );
    assert!(
        matches!(
            res,
            Err(crate::mesh::MeshError::Memory(
                crate::mesh::MeshMemoryError::Cells {
                    most: 1,
                    counted,
                    ..
                }
            )) if counted == crate::mesh::CellCount::from_usize(4)
        ),
        "expected Cells(4) for 4-leaf bucket at most=1, got {res:?}"
    );
    assert_eq!(
        retained, 0,
        "over-cap bucket must not retain leaf plans in per_leaf"
    );
}

/// `clip_and_build_mesh_with_work` must precharge cell emission, `LocalCellBvh`
/// construction, face sweeps, and per-line face sorting from the accepted cell
/// count before allocating cells or BVH nodes, scaling with aspect-subdivided
/// cell count and staying invariant under `D_4` transposition.
#[test]
fn clip_and_build_mesh_precharges_emission_bvh_and_line_sorts() {
    for n in [32usize, 256usize] {
        let piece = [rect(0, 0, (3 * n) as i64, 1)];
        let union = build_piece_union(&piece, &mut DiagonalBudget::default()).expect("union");
        let features =
            build_piece_features(&union, &[], &[], &[], dyadic_int(1), 3, 1).expect("features");
        let space = super::CoordSpace::new_exact(union.bound, 1);
        let sh = space.scale_shift;
        let leaf = [0i128, 0, ((3 * n) as i128) << sh, 1i128 << sh];
        let qt = super::BuiltQuadtree {
            space,
            h_fine: None,
            aspect: 3.0,
            leaves: vec![leaf],
            odd_pin_x_flanks: Vec::new(),
            odd_pin_y_flanks: Vec::new(),
        };

        // Measure raw leaf-clip work alone vs leaf-planning work (raw clip +
        // 2 * subs.len() for streamed aspect counting and plan allocation).
        let mut leaf_w = 100_000usize;
        let subs = crate::mesh::clip::clip_leaf_exact_subrects_for_test(
            leaf,
            sh,
            &features,
            true,
            Some(n),
            &mut leaf_w,
        )
        .expect("single subrect");
        assert_eq!(subs.len(), 1);
        let raw_plan_work = super::sort_step_cost(1).max(1) + (100_000 - leaf_w);
        let leaf_plan_work = raw_plan_work + 2 * subs.len();
        let pack_work = qt.leaves.len() + subs.len();
        let plan_work = leaf_plan_work + pack_work;
        let emit_work = crate::mesh::clip::mesh_emission_work_cost(n, 1);

        // Independent lower bound on actual `LocalCellBvh::build` item visits
        // across bbox, spread, coordinate extraction, bucket count, scratch
        // copy, and redistribution passes (excluding median selection) plus
        // cell emission and face sweeps.
        let depth = (usize::BITS - 1 - n.leading_zeros()) as usize;
        let indep_bvh_visits = n + depth * (7 * n) + 2 * n;
        let indep_min_emit = indep_bvh_visits + 5 * n;
        assert!(
            emit_work >= indep_min_emit,
            "n={n}: emit_work={emit_work} below independent visit bound {indep_min_emit}"
        );

        // Raw-clip-only work (before streamed count/plan debit), leaf-only work
        // (before `collect_kept_subrects` packs `kept`), planning-only work,
        // and under-charged emission work must all refuse with `ClipWork`
        // (not `QuadtreeNodes`).
        for short_work in [
            raw_plan_work,
            raw_plan_work + 1,
            leaf_plan_work,
            leaf_plan_work + pack_work - 1,
            plan_work,
            plan_work + 578,
            plan_work + indep_min_emit,
            plan_work + emit_work - 1,
        ] {
            let mut w = short_work;
            let res =
                crate::mesh::clip::clip_and_build_mesh_with_work(&qt, &features, n, false, &mut w);
            match res {
                Err(crate::mesh::MeshError::Memory(
                    err @ crate::mesh::MeshMemoryError::ClipWork { .. },
                )) => {
                    let msg = err.format_standalone();
                    assert!(
                        msg.contains(&crate::mesh::clip::MOST_CLIP_WORK.to_string()),
                        "expected MOST_CLIP_WORK in diagnostic: {msg}"
                    );
                    assert!(
                        !msg.contains("quadtree nodes"),
                        "clipping work refusal must not report quadtree nodes: {msg}"
                    );
                }
                Err(other) => {
                    panic!(
                        "n={n} short_work={short_work} expected ClipWork refusal, got {other:?}"
                    );
                }
                Ok(_) => {
                    panic!("n={n} short_work={short_work} unexpectedly succeeded");
                }
            }
            assert_eq!(w, 0);
        }

        // Verify `clip_leaf_bucket` itself refuses when only raw-clip work is
        // supplied (before aspect counting or plan allocation runs).
        let mut raw_bucket_w = 100_000 - leaf_w;
        let (raw_bucket_res, raw_retained) =
            crate::mesh::clip::clip_leaf_bucket_retained_len_for_test(
                &[0],
                &qt,
                &features,
                n,
                &mut raw_bucket_w,
            );
        assert!(matches!(
            raw_bucket_res,
            Err(crate::mesh::MeshError::Memory(
                crate::mesh::MeshMemoryError::ClipWork { .. }
            ))
        ));
        assert_eq!(raw_retained, 0);
        assert_eq!(raw_bucket_w, 0);

        let mut exact_w = plan_work + emit_work;
        let clipped = crate::mesh::clip::clip_and_build_mesh_with_work(
            &qt,
            &features,
            n,
            false,
            &mut exact_w,
        )
        .expect("exact work");
        assert_eq!(clipped.mesh.cells.len(), n);
        assert_eq!(exact_w, 0);
    }

    // With `record_sections = true`, per-line face sorting adds an exact
    // D_4-invariant debit across `2 x 64` and `64 x 2`.
    let run_bar = |transposed: bool, budget: usize| -> (Result<usize, String>, usize) {
        let piece = if transposed {
            [rect(0, 0, 128, 4)]
        } else {
            [rect(0, 0, 4, 128)]
        };
        let union = build_piece_union(&piece, &mut DiagonalBudget::default()).expect("bar union");
        let features =
            build_piece_features(&union, &[], &[], &[], dyadic_int(2), 3, 1).expect("bar feat");
        let qt =
            build_quadtree(&union, &features, dyadic_int(2), 3.0, 256, 3, None).expect("bar qt");
        let mut w = budget;
        let res =
            crate::mesh::clip::clip_and_build_mesh_with_work(&qt, &features, 256, true, &mut w)
                .map(|c| c.mesh.cells.len())
                .map_err(|e| format!("{e:?}"));
        (res, w)
    };
    let (ok0, rem0) = run_bar(false, crate::mesh::clip::MOST_CLIP_WORK);
    let (ok1, rem1) = run_bar(true, crate::mesh::clip::MOST_CLIP_WORK);
    assert_eq!(ok0, Ok(128));
    assert_eq!(ok1, Ok(128));
    assert_eq!(rem0, rem1);
    let exact = crate::mesh::clip::MOST_CLIP_WORK - rem0;
    let (fail0, w0) = run_bar(false, exact - 1);
    let (fail1, w1) = run_bar(true, exact - 1);
    assert!(fail0.is_err());
    assert!(fail1.is_err());
    assert_eq!(w0, 0);
    assert_eq!(w1, 0);
}

/// `clip_leaf_bucket` must check each leaf's cell count against the remaining
/// bucket capacity before materializing its `SubRectPlan` vector, so two
/// `M`-plan leaves with `most = M` or `most = M + 1` never hold `2M` live
/// plans simultaneously.
#[test]
fn clip_leaf_bucket_bounds_live_plans_before_next_leaf_allocation() {
    let half = 1024i64;
    let pairs = 512i64;
    let piece = [rect(0, 0, 2 * half, half)];
    let mut faces = Vec::with_capacity((pairs * 2) as usize);
    for i in 0..pairs {
        let x0 = 2 * i + 1;
        faces.push(rect(x0, 0, x0 + 1, half));
        let mx0 = 2 * half - (x0 + 1);
        faces.push(rect(mx0, 0, mx0 + 1, half));
    }
    let union = build_piece_union(&piece, &mut DiagonalBudget::default()).expect("union");
    let features = build_piece_features(&union, &[], &faces, &[], dyadic_int(half as u64), 3, 1)
        .expect("features");
    let space = super::CoordSpace::new_exact(union.bound, 1);
    let sh = space.scale_shift;
    let leaf_l = [0i128, 0, i128::from(half) << sh, i128::from(half) << sh];
    let leaf_r = [
        i128::from(half) << sh,
        0,
        i128::from(2 * half) << sh,
        i128::from(half) << sh,
    ];
    let qt = super::BuiltQuadtree {
        space,
        h_fine: dyadic_int(half as u64),
        aspect: 10_000.0,
        leaves: vec![leaf_l, leaf_r],
        odd_pin_x_flanks: Vec::new(),
        odd_pin_y_flanks: Vec::new(),
    };
    let mut single_w = crate::mesh::clip::MOST_CLIP_WORK;
    let per_leaf_plans = crate::mesh::clip::clip_leaf_exact_subrects_for_test(
        leaf_l,
        sh,
        &features,
        true,
        Some(4096),
        &mut single_w,
    )
    .expect("single leaf")
    .len();
    assert!(
        per_leaf_plans >= 1000,
        "expected >= 1000 plans per leaf, got {per_leaf_plans}"
    );
    let one_leaf_plan_bytes = per_leaf_plans * crate::mesh::clip::SUBRECT_PLAN_BYTES_FOR_TEST;
    let bucket = [0usize, 1usize];

    // Measure peak bytes for a single leaf (baseline) vs the two-leaf bucket at
    // `most = M` and `most = M + 1`: neither over-cap bucket may hold `2M`
    // materialized `SubRectPlan`s simultaneously.
    let single_bucket = [0usize];
    let (single_res, single_peak) = crate::tests::peak_of(|| {
        let mut w = crate::mesh::clip::MOST_CLIP_WORK;
        crate::mesh::clip::clip_leaf_bucket_retained_len_for_test(
            &single_bucket,
            &qt,
            &features,
            per_leaf_plans,
            &mut w,
        )
    });
    assert!(single_res.0.is_ok());
    assert_eq!(single_res.1, per_leaf_plans);

    for cap in [per_leaf_plans, per_leaf_plans + 1] {
        let ((res, retained), peak) = crate::tests::peak_of(|| {
            let mut w = crate::mesh::clip::MOST_CLIP_WORK;
            crate::mesh::clip::clip_leaf_bucket_retained_len_for_test(
                &bucket, &qt, &features, cap, &mut w,
            )
        });
        assert!(
            matches!(
                res,
                Err(crate::mesh::MeshError::Memory(
                    crate::mesh::MeshMemoryError::Cells { most, counted, .. }
                )) if most == cap
                    && counted == crate::mesh::CellCount::from_usize(2 * per_leaf_plans)
            ),
            "cap={cap} expected Cells({}), got {res:?}",
            2 * per_leaf_plans
        );
        assert_eq!(retained, 0);
        // Holding two full `SubRectPlan` vectors would exceed `single_peak +
        // one_leaf_plan_bytes`; streaming counts before materializing keeps
        // peak strictly below adding a second leaf's plans.
        assert!(
            peak < single_peak + one_leaf_plan_bytes / 2,
            "cap={cap}: peak={peak} exceeded single_peak={single_peak} + half_leaf={} (one_leaf_plans={one_leaf_plan_bytes})",
            one_leaf_plan_bytes / 2
        );
    }
}

/// Pin-`Face` isolation's `leaf_has_unshorted_cell_for_face` must precharge
/// grid endpoint binary searches for both the `Face` range and every selected
/// strip before running `partition_point`.
#[test]
fn leaf_has_unshorted_cell_for_face_charges_endpoint_lookups() {
    let piece = [rect(0, 0, 4, 4)];
    let face = [rect(1, 1, 2, 2)];
    let pins = [(3i128, 3i128)];
    let union = build_piece_union(&piece, &mut DiagonalBudget::default()).expect("union");
    let features =
        build_piece_features(&union, &[], &face, &pins, dyadic_int(4), 3, 1).expect("features");
    let space = super::CoordSpace::new_exact(union.bound, 1);
    let sh = space.scale_shift;
    let leaf = [0i128, 0, 4i128 << sh, 4i128 << sh];

    let mut full_w = 10_000usize;
    let full_res = crate::mesh::clip::leaf_has_unshorted_cell_for_face(
        leaf,
        &space,
        &features,
        features.raw_faces[0],
        features.pins[0],
        dyadic_int(4),
        3.0,
        &mut full_w,
    )
    .expect("full probe");
    let spent = 10_000 - full_w;
    // With `[1,1,2,2]` and pin `(1.5,1.5)`, `xs` and `ys` each have 5 grid
    // lines (`binary_search_steps(5) = 3`), so `lookup_cost = 12` plus
    // `1 * (12 + 4) = 16` strip lookup/corner units = 28 units beyond line and
    // strip-BVH collection alone.
    assert!(!full_res, "pin at face center shorts single [1,1,2,2] cell");
    assert!(
        spent >= 28,
        "expected endpoint lookup charges >= 28 units, got {spent}"
    );

    let mut tight_w = spent - 1;
    let tight_res = crate::mesh::clip::leaf_has_unshorted_cell_for_face(
        leaf,
        &space,
        &features,
        features.raw_faces[0],
        features.pins[0],
        dyadic_int(4),
        3.0,
        &mut tight_w,
    );
    assert!(matches!(
        tight_res,
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(tight_w, 0);

    let mut exact_w = spent;
    let exact_res = crate::mesh::clip::leaf_has_unshorted_cell_for_face(
        leaf,
        &space,
        &features,
        features.raw_faces[0],
        features.pins[0],
        dyadic_int(4),
        3.0,
        &mut exact_w,
    )
    .expect("exact probe");
    assert_eq!(exact_res, full_res);
    assert_eq!(exact_w, 0);

    // Adding distant critical coordinates outside `[0, 0, 4, 4]` must increase
    // the single-pin `closest_pin_chords` critical-list search debit in
    // proportion to `2 * (binary_search_steps(x_crit) + binary_search_steps(y_crit))`.
    let wide_piece = [rect(0, 0, 400, 400)];
    let mut wide_faces = vec![rect(1, 1, 2, 2)];
    for k in 0..64i64 {
        let base = 20 + k * 4;
        wide_faces.push(rect(base, base, base + 2, base + 2));
    }
    let wide_union = build_piece_union(&wide_piece, &mut DiagonalBudget::default()).expect("wide");
    let wide_features =
        build_piece_features(&wide_union, &[], &wide_faces, &pins, dyadic_int(4), 3, 1)
            .expect("wide features");
    let wide_space = super::CoordSpace::new_exact(wide_union.bound, 1);
    let wsh = wide_space.scale_shift;
    let wide_leaf = [0i128, 0, 4i128 << wsh, 4i128 << wsh];
    let mut wide_w = 100_000usize;
    let wide_res = crate::mesh::clip::leaf_has_unshorted_cell_for_face(
        wide_leaf,
        &wide_space,
        &wide_features,
        wide_features.raw_faces[0],
        wide_features.pins[0],
        dyadic_int(4),
        3.0,
        &mut wide_w,
    )
    .expect("wide probe");
    assert!(!wide_res);
    let wide_spent = 100_000 - wide_w;
    let expected_crit_delta = 2
        * (crate::exact::binary_search_steps(wide_features.x_crit_int.len())
            + crate::exact::binary_search_steps(wide_features.y_crit_int.len()))
        - 2 * (crate::exact::binary_search_steps(features.x_crit_int.len())
            + crate::exact::binary_search_steps(features.y_crit_int.len()));
    assert!(expected_crit_delta >= 16);
    assert!(
        wide_spent >= spent + expected_crit_delta,
        "wide_spent={wide_spent} missing single-pin critical search delta >= {expected_crit_delta} over spent={spent}"
    );
    let mut wide_short = wide_spent - 1;
    assert!(matches!(
        crate::mesh::clip::leaf_has_unshorted_cell_for_face(
            wide_leaf,
            &wide_space,
            &wide_features,
            wide_features.raw_faces[0],
            wide_features.pins[0],
            dyadic_int(4),
            3.0,
            &mut wide_short,
        ),
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(wide_short, 0);
}

/// Natural orthogonal extraction must charge per-chord binary searches across
/// multi-tooth combs sharing a mesh line, and critical `collect_chord_cells`
/// must charge collinear line-face lookups, endpoint searches, and overlap scans.
#[test]
fn ortho_chord_lookups_charge_binary_searches_and_collinear_scans() {
    // 1. Comb with 16 separated teeth crossing the same horizontal mesh line y = 4.
    let teeth = 16i64;
    let mut comb = vec![rect(0, 0, teeth * 4, 2)];
    for k in 0..teeth {
        comb.push(rect(k * 4, 2, k * 4 + 2, 8));
    }
    let raw_comb = meshed_raw_for_test(
        &comb,
        MeshSize::int(2),
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut DiagonalBudget::default(),
    )
    .expect("comb raw");
    let empty_set = std::collections::HashSet::new();
    let empty_pins = HashMap::new();
    let comb_graph = RootGraph::build(
        &raw_comb.mesh,
        0,
        &mut |n| n,
        &empty_set,
        &empty_pins,
        &empty_set,
    );
    let mut full_ob = OrthoBudget::default();
    let full_start = full_ob.steps_left;
    crate::mesh::ortho::extract_ortho_sections(
        &raw_comb.mesh,
        &raw_comb.face_geom,
        &raw_comb.x_line_faces,
        &raw_comb.y_line_faces,
        &comb_graph,
        &[],
        &raw_comb.features,
        &raw_comb.odd_pin_x_flanks,
        &raw_comb.odd_pin_y_flanks,
        0,
        None,
        &mut full_ob,
    )
    .expect("comb ortho");
    let exact_comb_steps = full_start - full_ob.steps_left;
    let y4_faces = raw_comb
        .y_line_faces
        .get(&crate::mesh::coords::LineKey::from_int(4))
        .expect("y=4 faces")
        .len();
    assert!(y4_faces >= teeth as usize);
    let min_expected_y4_lookup =
        (teeth as usize) * (crate::exact::binary_search_steps(y4_faces) + 1) + 3 * y4_faces;
    assert!(
        exact_comb_steps >= min_expected_y4_lookup,
        "comb steps {exact_comb_steps} below y=4 lookup floor {min_expected_y4_lookup}"
    );
    let mut tight_comb = OrthoBudget {
        steps_left: exact_comb_steps - 1,
        faces_left: crate::mesh::MOST_SECTION_FACES,
    };
    assert!(matches!(
        crate::mesh::ortho::extract_ortho_sections(
            &raw_comb.mesh,
            &raw_comb.face_geom,
            &raw_comb.x_line_faces,
            &raw_comb.y_line_faces,
            &comb_graph,
            &[],
            &raw_comb.features,
            &raw_comb.odd_pin_x_flanks,
            &raw_comb.odd_pin_y_flanks,
            0,
            None,
            &mut tight_comb,
        ),
        Err(Raised::Memory(_))
    ));
    assert_eq!(tight_comb.steps_left, 0);

    // 2. Critical `collect_chord_cells` on a 4 x 64 bar with 32 collinear faces
    //    along `x = 2`: must charge BTreeMap lookup + 2 * binary_search_steps(32)
    //    + overlap scan (32) beyond BVH traversal alone.
    let bar = [rect(0, 0, 4, 64)];
    let raw_bar = meshed_raw_for_test(
        &bar,
        MeshSize::int(2),
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut DiagonalBudget::default(),
    )
    .expect("bar raw");
    let at = crate::mesh::coords::LineKey::from_int(2);
    let on_line_len = raw_bar.x_line_faces.get(&at).expect("x=2 faces").len();
    assert_eq!(on_line_len, 32);

    let mut bvh_only = OrthoBudget::default();
    let bvh_start = bvh_only.steps_left;
    let empty_line_faces = BTreeMap::new();
    let _ = crate::mesh::ortho::collect_chord_cells(
        &raw_bar.mesh,
        &raw_bar.face_geom,
        &empty_line_faces,
        Axis::X,
        at,
        0,
        64,
        &mut bvh_only,
    )
    .expect("bvh only");
    let bvh_steps = bvh_start - bvh_only.steps_left;

    let mut with_faces = OrthoBudget::default();
    let wf_start = with_faces.steps_left;
    let cells = crate::mesh::ortho::collect_chord_cells(
        &raw_bar.mesh,
        &raw_bar.face_geom,
        &raw_bar.x_line_faces,
        Axis::X,
        at,
        0,
        64,
        &mut with_faces,
    )
    .expect("with collinear faces");
    assert_eq!(cells.len(), 64);
    let full_steps = wf_start - with_faces.steps_left;
    let extra_collinear = 2 * crate::exact::binary_search_steps(on_line_len) + on_line_len;
    assert!(
        full_steps >= bvh_steps + extra_collinear,
        "full_steps={full_steps} missing collinear search/scan charge >= {extra_collinear} over bvh_steps={bvh_steps}"
    );

    let mut short_ob = OrthoBudget {
        steps_left: full_steps - 1,
        faces_left: crate::mesh::MOST_SECTION_FACES,
    };
    assert!(matches!(
        crate::mesh::ortho::collect_chord_cells(
            &raw_bar.mesh,
            &raw_bar.face_geom,
            &raw_bar.x_line_faces,
            Axis::X,
            at,
            0,
            64,
            &mut short_ob,
        ),
        Err(Raised::Memory(_))
    ));
}

/// `split_marked_quadtree_leaves` must account for child overlap queries and
/// node charges as a group so upper-left and y-reflected lower-left marked
/// leaves produce identical outcomes and final `(allocated, work_left)`
/// counters for every work and remaining-node budget.
#[test]
fn split_marked_quadtree_leaves_counters_match_under_reflection() {
    let strip = [rect(0, 0, 8, 2)];
    let union = build_piece_union(&strip, &mut DiagonalBudget::default()).expect("strip union");
    let features =
        build_piece_features(&union, &[], &[], &[], dyadic_int(2), 3, 1).expect("strip feat");
    let run = |leaf: super::QtKey,
               init_work: usize,
               rem_nodes: usize|
     -> (Result<usize, String>, usize, usize) {
        let mut frame = super::QuadtreeFrame::new(union.bound, dyadic_int(2).expect("d"), 3, None)
            .expect("frame");
        let mut leaf_set = std::collections::BTreeSet::from([leaf]);
        let marked = std::collections::BTreeSet::from([leaf]);
        let mut face_leaves = HashMap::new();
        let mut leaf_faces = HashMap::new();
        let mut allocated = super::MOST_QUADTREE_NODES - rem_nodes;
        let mut work_left = init_work;
        let res = super::split_marked_quadtree_leaves(
            &mut frame,
            &mut leaf_set,
            &marked,
            &mut face_leaves,
            &mut leaf_faces,
            &features,
            &mut allocated,
            &mut work_left,
        )
        .map(|()| leaf_set.len())
        .map_err(|e| format!("{e:?}"));
        (res, allocated, work_left)
    };

    // Upper-left `(1, 0, 1)` visits occupied children first; lower-left
    // `(1, 0, 0)` (its reflection across `y = 1`) visits empty children first.
    let upper_left = (1u32, 0u128, 1u128);
    let lower_left = (1u32, 0u128, 0u128);
    assert_eq!(run(upper_left, 5, 1), run(lower_left, 5, 1));
    assert_eq!(run(upper_left, 5, 1).2, 0);

    for rem_nodes in 0..=4usize {
        for init_work in 0..=20usize {
            assert_eq!(
                run(upper_left, init_work, rem_nodes),
                run(lower_left, init_work, rem_nodes),
                "reflection mismatch at init_work={init_work}, rem_nodes={rem_nodes}"
            );
        }
    }
    // Generous budget succeeds identically with 2 occupied children in both.
    let ok_u = run(upper_left, 20, 4);
    assert_eq!(ok_u.0, Ok(2));
    assert_eq!(ok_u, run(lower_left, 20, 4));
}

/// `RawMesh::finalize_sections` must debit `RootGraph::build` against
/// `OrthoBudget` before allocating `RootGraph` or running `collect_specials`,
/// so an exhausted `OrthoBudget` refuses immediately with zero graph
/// allocation even when `DiagonalBudget` is ample.
#[test]
fn finalize_sections_refuses_exhausted_ortho_budget_before_root_graph_alloc() {
    let bar = [rect(0, 0, 4096, 4)];
    let raw = meshed_raw_for_test(
        &bar,
        MeshSize::int(2),
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut DiagonalBudget::default(),
    )
    .expect("bar raw");
    assert_eq!(raw.mesh.cells.len(), 4096);
    let empty_set = std::collections::HashSet::new();
    let empty_pins = HashMap::new();
    let graph_cost = RootGraph::build_cost(&raw.mesh);

    for steps in [0usize, graph_cost - 1] {
        let mut ortho_b = OrthoBudget {
            steps_left: steps,
            faces_left: crate::mesh::MOST_SECTION_FACES,
        };
        let mut diag_b = DiagonalBudget::default();
        let (res, peak) = crate::tests::peak_of(|| {
            raw.finalize_sections(
                "m1",
                "a",
                0,
                &mut |n| n,
                &empty_set,
                &empty_pins,
                &empty_set,
                LayerSections::KeepAllDiagonals,
                None,
                &mut ortho_b,
                &mut diag_b,
            )
        });
        assert!(
            matches!(res, Err(Raised::Memory(_))),
            "steps={steps} < graph_cost={graph_cost} must refuse before RootGraph::build"
        );
        assert_eq!(ortho_b.steps_left, 0);
        assert_eq!(
            diag_b.steps_left,
            crate::mesh::MOST_DIAGONAL_STEPS,
            "exhausted ortho budget must refuse before debiting diag_budget"
        );
        // `RootGraph` for 4096 cells / ~6142 faces allocates > 300 KiB;
        // refusing up front allocates only the error string (< 4 KiB).
        assert!(
            peak < 4096,
            "steps={steps}: expected < 4096 B on upfront refusal, got {peak} B"
        );
    }
}

/// Feature preparation must charge full `symmetric_bvh_build_steps` for pin,
/// strip, and concave BVHs, and initial `Unbounded` clipping work exhaustion
/// must report `ClipWork` against `MOST_QUADTREE_NODES` rather than claiming a
/// quadtree-node overflow.
#[test]
fn feature_bvhs_charge_symmetric_build_and_unbounded_clip_reports_clip_work() {
    // 1. `64 x 2` nm bar with 32 pins at doubled coords `(4i + 1, 1)` adds no
    //    integer critical coordinates; `Point2dBvh::build` still performs five
    //    balanced partition levels (>= 929 item visits excluding median
    //    selection and leaf writes).
    let bar = [rect(0, 0, 64, 2)];
    let bar_union = build_piece_union(&bar, &mut DiagonalBudget::default()).expect("bar union");
    let pins: Vec<(i128, i128)> = (0..32i128).map(|i| (4 * i + 1, 1)).collect();

    let mut w_no_pins = super::MOST_FEATURE_WORK;
    let mut s0 = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    super::build_piece_features_with_budgets(
        &bar_union,
        &[],
        &[],
        &[],
        dyadic_int(2),
        3,
        1,
        &mut w_no_pins,
        &mut s0,
    )
    .expect("bar without pins");
    let spent_no_pins = super::MOST_FEATURE_WORK - w_no_pins;

    let mut w_pins = super::MOST_FEATURE_WORK;
    let mut s1 = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    super::build_piece_features_with_budgets(
        &bar_union,
        &[],
        &[],
        &pins,
        dyadic_int(2),
        3,
        1,
        &mut w_pins,
        &mut s1,
    )
    .expect("bar with 32 pins");
    let spent_with_pins = super::MOST_FEATURE_WORK - w_pins;
    let pin_delta = spent_with_pins - spent_no_pins;
    assert!(
        pin_delta >= crate::exact::symmetric_bvh_build_steps(32),
        "32-pin feature delta={pin_delta} below symmetric_bvh_build_steps(32)={}",
        crate::exact::symmetric_bvh_build_steps(32)
    );
    assert!(
        pin_delta > 2_000,
        "pin_delta={pin_delta} must dominate 929+ visits"
    );

    // Refusal at `spent_with_pins - 1` reports `FeatureWork`, never `QuadtreeNodes`.
    let mut w_short = spent_with_pins - 1;
    let mut s2 = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    match super::build_piece_features_with_budgets(
        &bar_union,
        &[],
        &[],
        &pins,
        dyadic_int(2),
        3,
        1,
        &mut w_short,
        &mut s2,
    ) {
        Err(crate::mesh::MeshError::Memory(
            err @ crate::mesh::MeshMemoryError::FeatureWork { .. },
        )) => {
            let msg = err.format_standalone();
            assert!(msg.contains(&super::MOST_FEATURE_WORK.to_string()), "{msg}");
            assert!(!msg.contains("quadtree nodes"), "{msg}");
        }
        Err(other) => panic!("expected FeatureWork refusal, got {other:?}"),
        Ok(_) => panic!("expected FeatureWork refusal, got Ok"),
    }
    assert_eq!(w_short, 0);

    // 2. Single rectangle on the `Unbounded` path with zero initial clipping
    //    work must report `ClipWork { limit: MOST_QUADTREE_NODES }`, never
    //    `QuadtreeNodes`.
    let unit = [rect(0, 0, 4, 4)];
    let unit_union = build_piece_union(&unit, &mut DiagonalBudget::default()).expect("unit union");
    let unit_feat =
        build_piece_features(&unit_union, &[], &[], &[], None, 3, 1).expect("unit feat");
    let mut zero_w = 0usize;
    match super::build_quadtree_with_isolation_work(
        &unit_union,
        &unit_feat,
        None,
        3.0,
        MOST_CELLS,
        3,
        None,
        &mut zero_w,
    ) {
        Err(crate::mesh::MeshError::Memory(
            err @ crate::mesh::MeshMemoryError::ClipWork { limit, .. },
        )) => {
            assert_eq!(limit, super::MOST_QUADTREE_NODES);
            let msg = err.format_standalone();
            assert!(
                msg.contains(&super::MOST_QUADTREE_NODES.to_string()),
                "{msg}"
            );
            assert!(!msg.contains("quadtree nodes"), "{msg}");
        }
        Err(other) => panic!("expected ClipWork refusal on Unbounded zero work, got {other:?}"),
        Ok(_) => panic!("expected ClipWork refusal on Unbounded zero work, got Ok"),
    }
    assert_eq!(zero_w, 0);

    // 3. `Unbounded` active-face BVH work exhaustion on a `4 x 4` nm square
    //    with a covering face and centered pin (initial clip cost + 3 work
    //    units: pair collection + dedup pass, BVH debit fails) must report
    //    `RefinementWork`, never a fictitious `QuadtreeNodes` overflow.
    let face_full = [rect(0, 0, 4, 4)];
    let center_pin = [(4i128, 4i128)];
    let iso_feat = build_piece_features(&unit_union, &[], &face_full, &center_pin, None, 3, 1)
        .expect("iso feat");
    let iso_space = super::CoordSpace::new_exact(unit_union.bound, 2);
    let mut init_w = super::MOST_QUADTREE_NODES;
    let init_boxes =
        crate::mesh::clip::initial_no_size_subrects(&iso_space, &iso_feat, MOST_CELLS, &mut init_w)
            .expect("initial box");
    assert_eq!(init_boxes.len(), 1);
    let init_cost = super::MOST_QUADTREE_NODES - init_w;
    let mut bvh_short_w = init_cost + 3;
    match super::build_quadtree_with_isolation_work(
        &unit_union,
        &iso_feat,
        None,
        3.0,
        MOST_CELLS,
        3,
        None,
        &mut bvh_short_w,
    ) {
        Err(crate::mesh::MeshError::Memory(
            err @ crate::mesh::MeshMemoryError::RefinementWork { .. },
        )) => {
            let msg = err.format_standalone();
            assert!(
                msg.contains(&super::MOST_QUADTREE_NODES.to_string()),
                "{msg}"
            );
            assert!(!msg.contains("quadtree nodes"), "{msg}");
        }
        Err(other) => panic!("expected RefinementWork refusal on active-face BVH, got {other:?}"),
        Ok(_) => panic!("expected RefinementWork refusal on active-face BVH, got Ok"),
    }
    assert_eq!(bvh_short_w, 0);

    // 4. `initial_no_size_subrects` with caller `most = 40_000_000` (>
    //    `MOST_QUADTREE_NODES = 33_554_432`) on a `10_000 x 10_000` square with
    //    3,000 unit cuts at `(2i+1, 2i+1)` (`6001 x 6001 = 36_012_001` grid
    //    cells) must report the enforced effective cap (`33_554_432`), not
    //    `40_000_000`.
    let big_sq = [rect(0, 0, 10_000, 10_000)];
    let big_cuts: Vec<Rect> = (0..3_000i64)
        .map(|i| rect(2 * i + 1, 2 * i + 1, 2 * i + 2, 2 * i + 2))
        .collect();
    let big_union = build_piece_union(&big_sq, &mut DiagonalBudget::default()).expect("big union");
    let big_feat =
        build_piece_features(&big_union, &big_cuts, &[], &[], None, 3, 1).expect("big feat");
    let big_space = super::CoordSpace::new_exact(big_union.bound, 2);
    let mut big_w = super::MOST_QUADTREE_NODES;
    match crate::mesh::clip::initial_no_size_subrects(&big_space, &big_feat, 40_000_000, &mut big_w)
    {
        Err(crate::mesh::MeshError::Memory(
            err @ crate::mesh::MeshMemoryError::Cells { most, counted, .. },
        )) => {
            assert_eq!(most, super::MOST_QUADTREE_NODES);
            assert_eq!(counted, crate::mesh::CellCount::from_usize(36_012_001));
            let msg = err.format_standalone();
            assert!(msg.contains("more than 33554432 cells"), "{msg}");
            assert!(!msg.contains("40000000"), "{msg}");
        }
        Err(other) => panic!("expected Cells with effective cap, got {other:?}"),
        Ok(_) => panic!("expected Cells refusal on 6001x6001 grid"),
    }
}

/// Aspect subdivision evaluates `long > aspect * short` and its ceiling in
/// exact `U384` arithmetic over IEEE-754 mantissas so lengths past `2^53` nm
/// (e.g. `(3 * 2^52 + 1) x 2^52` at `aspect = 3.0`) never lose precision and admit
/// a mesh above `most = 1`.
#[test]
fn exact_aspect_subdivision_enforces_cell_cap_past_2_to_53() {
    let h = 1i64 << 52;
    let w_over = 3 * h + 1;
    let w_exact = 3 * h;

    for r in [rect(0, 0, w_over, h), rect(0, 0, h, w_over)] {
        let union = build_piece_union(&[r], &mut DiagonalBudget::default()).expect("union");
        let feat = build_piece_features(&union, &[], &[], &[], None, 3, 1).expect("feat");
        let qt = build_quadtree(&union, &feat, None, 3.0, 1, 3, None).expect("qt");
        match crate::mesh::clip_and_build_mesh(&qt, &feat, 1, false, false) {
            Err(crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::Cells {
                most,
                counted,
                ..
            })) => {
                assert_eq!(most, 1);
                assert_eq!(counted, crate::mesh::CellCount::from_usize(2));
            }
            Err(other) => panic!("expected exact 2-cell refusal for {r:?}, got {other:?}"),
            Ok(_) => panic!("must not admit 1-cell budget for {r:?}"),
        }
        let mesh = meshed(&[r], MeshSize::Unbounded, 3.0, &[], 2).expect("most=2 succeeds");
        assert_eq!(mesh.cells.len(), 2, "expected 2 cells for {r:?}");
    }

    let exact_mesh = meshed(&[rect(0, 0, w_exact, h)], MeshSize::Unbounded, 3.0, &[], 1)
        .expect("exact 3*2^52 x 2^52 fits in 1 cell");
    assert_eq!(exact_mesh.cells.len(), 1);
}

/// Exhausting `MOST_BOUNDARY_INDEX_ENTRIES` while ample `MOST_FEATURE_WORK`
/// remains must report `MeshMemoryError::BoundaryIndexSlots`, never claiming
/// feature-work exhaustion; `build_merged_with_levels_many_budgeted` must
/// attribute `Slots` vs `Work` identically regardless of set ordering.
#[test]
fn boundary_index_slot_exhaustion_reports_slot_limit_not_feature_work() {
    let n = 100_000i64;
    let sq = [rect(0, 0, 2 * n + 2, 2 * n + 2)];
    let faces: Vec<Rect> = (0..n)
        .map(|i| rect(2 * i + 1, 2 * i + 1, 2 * i + 2, 2 * i + 2))
        .collect();
    let union = build_piece_union(&sq, &mut DiagonalBudget::default()).expect("sq union");
    let mut work_left = super::MOST_FEATURE_WORK;
    let mut slots_left = crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES;
    match super::build_piece_features_with_budgets(
        &union,
        &[],
        &faces,
        &[],
        None,
        3,
        1,
        &mut work_left,
        &mut slots_left,
    ) {
        Err(crate::mesh::MeshError::Memory(
            err @ crate::mesh::MeshMemoryError::BoundaryIndexSlots { .. },
        )) => {
            let msg = err.format_standalone();
            assert!(
                msg.contains(&crate::mesh::strip_bvh::MOST_BOUNDARY_INDEX_ENTRIES.to_string()),
                "{msg}"
            );
            assert!(msg.contains("boundary-index slots"), "{msg}");
            assert!(
                !msg.contains(&super::MOST_FEATURE_WORK.to_string()),
                "{msg}"
            );
            assert_eq!(slots_left, 0);
            assert!(work_left > 0, "ample feature work should remain");
        }
        Err(other) => panic!("expected BoundaryIndexSlots, got {other:?}"),
        Ok(_) => panic!("expected BoundaryIndexSlots refusal on 100k faces"),
    }

    // Order-invariant `Slots` vs `Work` attribution across unequal level sets.
    let small: Vec<(i128, i128, i128, u8)> = vec![(1, 0, 10, 0)];
    let large: Vec<(i128, i128, i128, u8)> = (0..8i128).map(|k| (k * 2, 0, 10, 0)).collect();
    let mut probe_s = 10_000usize;
    let mut probe_w = 10_000usize;
    crate::mesh::strip_bvh::BoundaryBvh::build_merged_with_levels_many_budgeted(
        [small.clone(), large.clone()],
        &mut probe_s,
        &mut probe_w,
    )
    .expect("probe pair");
    let total_needed = 10_000 - probe_s;
    let mut small_s = 10_000usize;
    let mut small_w = 10_000usize;
    crate::mesh::strip_bvh::BoundaryBvh::build_merged_with_levels_many_budgeted(
        [small.clone()],
        &mut small_s,
        &mut small_w,
    )
    .expect("probe small");
    let small_needed = 10_000 - small_s;
    let large_needed = total_needed - small_needed;
    assert!(large_needed > small_needed);

    // Choose `slots_left` and `work_left` between `large_needed` and
    // `total_needed` (with `work_left < large_needed < slots_left < total_needed`):
    // both `[small, large]` and `[large, small]` must return `Slots`!
    let mid_work = large_needed - 1;
    let mid_slots = total_needed - 1;
    for sets in [
        [small.clone(), large.clone()],
        [large.clone(), small.clone()],
    ] {
        let mut s = mid_slots;
        let mut w = mid_work;
        let res = crate::mesh::strip_bvh::BoundaryBvh::build_merged_with_levels_many_budgeted(
            sets, &mut s, &mut w,
        );
        assert_eq!(
            res.err(),
            Some(crate::mesh::strip_bvh::BoundaryIndexLimit::Slots)
        );
    }
}

/// `collect_odd_pin_flanks` charges flank pushes and flank sorting/deduping to
/// the refinement work budget before mutating or sorting flank vectors.
#[test]
fn collect_odd_pin_flanks_charges_pushes_and_sorting_before_allocating() {
    let unit = [rect(0, 0, 4, 4)];
    let unit_union = build_piece_union(&unit, &mut DiagonalBudget::default()).expect("unit union");
    let center_pin = [(4i128, 4i128)];
    let feat =
        build_piece_features(&unit_union, &[], &[], &center_pin, None, 3, 1).expect("pin feat");
    let space = super::CoordSpace::new_exact(unit_union.bound, 2);
    let mut init_w = super::MOST_QUADTREE_NODES;
    let init_boxes =
        crate::mesh::clip::initial_no_size_subrects(&space, &feat, MOST_CELLS, &mut init_w)
            .expect("initial box");
    assert_eq!(init_boxes.len(), 1);
    let init_cost = super::MOST_QUADTREE_NODES - init_w;

    // 1 step covers only the single pin-BVH lookup; flank pushes (4) must
    // refuse with `RefinementWork` rather than allocating and sorting on zero
    // remaining work.
    let mut w_after_query = init_cost + 1;
    assert!(matches!(
        super::build_quadtree_with_isolation_work(
            &unit_union,
            &feat,
            None,
            3.0,
            MOST_CELLS,
            3,
            None,
            &mut w_after_query,
        ),
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(w_after_query, 0);

    // 1 + 4 steps cover lookup + pushes, leaving 0 before flank sorting/dedup.
    let mut w_before_sort = init_cost + 5;
    assert!(matches!(
        super::build_quadtree_with_isolation_work(
            &unit_union,
            &feat,
            None,
            3.0,
            MOST_CELLS,
            3,
            None,
            &mut w_before_sort,
        ),
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(w_before_sort, 0);

    // Exact total: `init_cost + 1 (query) + 4 (flanks) + 2 * (sort_step_cost(2) + 2)`.
    let exact_flank_work = init_cost + 1 + 4 + 2 * (super::sort_step_cost(2) + 2);
    let mut w_exact = exact_flank_work;
    let qt = super::build_quadtree_with_isolation_work(
        &unit_union,
        &feat,
        None,
        3.0,
        MOST_CELLS,
        3,
        None,
        &mut w_exact,
    )
    .expect("exact flank work succeeds");
    assert_eq!(w_exact, 0);
    assert_eq!(qt.odd_pin_x_flanks.len(), 2);
    assert_eq!(qt.odd_pin_y_flanks.len(), 2);
}

/// `CellCount::mul` uses `U384::checked_mul` so a `p * q` product whose factor
/// bit lengths sum to 385 yet whose exact product fits in 384 bits stays
/// `CellCount::Exact` instead of losing precision through `f64`.
#[test]
fn exact_u384_aspect_product_preserves_384_bit_cell_count() {
    let r = [rect(0, 0, 3, 2)];
    let aspect = 5.0 * 2.0_f64.powi(-194);
    let union = build_piece_union(&r, &mut DiagonalBudget::default()).expect("3x2 union");
    let feat = build_piece_features(&union, &[], &[], &[], None, 3, 1).expect("3x2 feat");
    let qt = build_quadtree(&union, &feat, None, aspect, 1, 3, None).expect("3x2 qt");
    let expected_p = crate::exact::U384::from_u64(6)
        .shl(192)
        .div_ceil(crate::exact::U384::from_u64(5));
    let expected_q = crate::exact::U384::from_u64(8)
        .shl(192)
        .div_ceil(crate::exact::U384::from_u64(15));
    assert_eq!(expected_p.bit_len() + expected_q.bit_len(), 385);
    let expected_prod = expected_p
        .checked_mul(expected_q)
        .expect("product fits in 384 bits");
    match crate::mesh::clip_and_build_mesh(&qt, &feat, 1, false, false) {
        Err(crate::mesh::MeshError::Memory(crate::mesh::MeshMemoryError::Cells {
            most,
            counted,
            ..
        })) => {
            assert_eq!(most, 1);
            assert_eq!(counted, crate::mesh::CellCount::from_u384(expected_prod));
        }
        Err(other) => panic!("expected exact 384-bit Cells refusal, got {other:?}"),
        Ok(_) => panic!("expected Cells refusal at most = 1"),
    }
}

/// Unbounded multi-pin bisection and slot-based pin-`Face` isolation must
/// charge the full rescaling pass (`boxes.len()` or `slots.len()`) before
/// advancing `scale_shift` and bit-shifting every live box on an odd split.
#[test]
fn unbounded_odd_span_rescale_charges_all_boxes_and_slots_before_shifting() {
    use std::collections::{BTreeSet, HashMap};

    // 1. Multi-pin bisection on a `17 x 1` nm leaf (width 68 at scale_shift=2,
    //    split 1 -> 34, split 2 -> 17 odd!) with pins at `(1, 0.5)` and
    //    `(1.5, 0.5)` plus 50 untouched boxes: the odd-width wave must charge
    //    `next_live + boxes.len()` before rescaling.
    let bar = [rect(0, 0, 17, 1)];
    let pins = [(2i128, 1i128), (3i128, 1i128)];
    let bar_union = build_piece_union(&bar, &mut DiagonalBudget::default()).expect("bar union");
    let bar_feat = build_piece_features(&bar_union, &[], &[], &pins, None, 3, 1).expect("bar feat");
    let mut boxes: Vec<super::LeafBox> = vec![[0, 0, 17, 4]];
    for k in 0..50i128 {
        boxes.push([100 + k * 4, 0, 104 + k * 4, 4]);
    }
    let n_boxes = boxes.len();
    let next_live = n_boxes + 1;
    // Measure exact work of one pass up to `to_split` (scan `n_boxes` + pin queries).
    let mut space_probe = super::CoordSpace::new_exact(bar_union.bound, 2);
    let mut scan_q = 10_000usize;
    let mut hit = Vec::new();
    for &[x0, y0, x1, y1] in &boxes {
        hit.clear();
        assert!(bar_feat.pin_bvh.collect_in_closed_scaled_budgeted(
            x0,
            y0,
            x1,
            y1,
            space_probe.scale_shift - 1,
            &mut hit,
            &mut scan_q,
        ));
    }
    let query_work = 10_000 - scan_q;
    let short_work = n_boxes + query_work + next_live;
    let mut alloc_short = n_boxes;
    let mut w_short = short_work;
    let res = super::bisect_no_size_multi_pins(
        boxes.clone(),
        &mut space_probe,
        &bar_feat,
        MOST_CELLS,
        &mut alloc_short,
        &mut w_short,
    );
    assert!(matches!(
        res,
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(w_short, 0);
    assert_eq!(
        space_probe.scale_shift, 2,
        "must refuse before advancing scale_shift or rescaling boxes"
    );

    // 2. Slot-based pin-`Face` split on an odd-width box `[0, 0, 17, 4]` with
    //    50 additional untouched slots must charge `total_kids + slots.len()`
    //    before advancing `scale_shift` or shifting any slot.
    let mut slots: Vec<Option<super::LeafBox>> = boxes.into_iter().map(Some).collect();
    let mut slot_space = super::CoordSpace::new_exact(bar_union.bound, 2);
    let mut marked = BTreeSet::new();
    marked.insert(0usize);
    let mut face_boxes: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut box_faces: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut live_boxes = slots.len();
    let mut slot_alloc = slots.len();
    // Giving only `total_kids = 2` (without `slots.len()`) must refuse before rescaling.
    let mut slot_w_short = 2usize;
    let slot_res = super::split_marked_no_size_slots(
        &mut slots,
        &mut slot_space,
        &marked,
        &mut face_boxes,
        &mut box_faces,
        &bar_feat,
        MOST_CELLS,
        &mut live_boxes,
        &mut slot_alloc,
        &mut slot_w_short,
    );
    assert!(matches!(
        slot_res,
        Err(crate::mesh::MeshError::Memory(
            crate::mesh::MeshMemoryError::RefinementWork { .. }
        ))
    ));
    assert_eq!(slot_w_short, 0);
    assert_eq!(slot_space.scale_shift, 2);
    assert_eq!(slots[0], Some([0, 0, 17, 4]));
    assert_eq!(slots[1], Some([100, 0, 104, 4]));

    // Giving `total_kids + slots.len()` succeeds and rescales cleanly.
    let mut slot_w_exact = 2 + slots.len();
    super::split_marked_no_size_slots(
        &mut slots,
        &mut slot_space,
        &marked,
        &mut face_boxes,
        &mut box_faces,
        &bar_feat,
        MOST_CELLS,
        &mut live_boxes,
        &mut slot_alloc,
        &mut slot_w_exact,
    )
    .expect("exact rescale + split budget succeeds");
    assert_eq!(slot_w_exact, 0);
    assert_eq!(slot_space.scale_shift, 3);
    assert_eq!(slots[1], Some([200, 0, 208, 8]));
}

/// Reflecting a plate whose clipped subrectangle cell products overflow `U384`
/// must report an identical cell count lower bound in its refusal message
/// (never drifting with non-associative `f64` traversal-order summation).
#[test]
fn reflected_overflow_aspect_refusal_prints_identical_cell_count() {
    let plate = [rect(0, 0, 5, 1)];
    let aspect = f64::from_bits(0x339c_67f8_b20f_c467);
    let err_orig = meshed(&plate, MeshSize::int(16), aspect, &[rect(1, 0, 2, 1)], 3)
        .expect_err("orig must refuse");
    let err_refl = meshed(&plate, MeshSize::int(16), aspect, &[rect(3, 0, 4, 1)], 3)
        .expect_err("reflected must refuse");
    assert_eq!(
        format!("{err_orig:?}"),
        format!("{err_refl:?}"),
        "refusal messages must match identically under reflection"
    );

    // Three exact `U384` terms whose sum exceeds `2^384` must also yield the
    // exact same lower bound regardless of accumulation order.
    let big_a = crate::mesh::CellCount::from_u384(crate::exact::U384::ONE.shl(383));
    let big_b = crate::mesh::CellCount::from_u384(crate::exact::U384::ONE.shl(382));
    let mut acc_ab = crate::mesh::CellCountAccum::ZERO;
    for t in [big_a, big_a, big_b] {
        acc_ab.add(t);
    }
    let mut acc_ba = crate::mesh::CellCountAccum::ZERO;
    for t in [big_b, big_a, big_a] {
        acc_ba.add(t);
    }
    assert_eq!(acc_ab.finish(), acc_ba.finish());
    assert_eq!(acc_ab.finish(), crate::mesh::CellCount::at_least_pow2(384));

    // Mixing an `AtLeastPow2(200)` term with exact terms below `2^200` must
    // preserve `2^200` rather than inflating to `2^384`.
    let mut acc_mixed = crate::mesh::CellCountAccum::ZERO;
    acc_mixed.add(crate::mesh::CellCount::from_usize(100));
    acc_mixed.add(crate::mesh::CellCount::at_least_pow2(200));
    assert_eq!(
        acc_mixed.finish(),
        crate::mesh::CellCount::at_least_pow2(200)
    );

    // Adding `used` past `U384::MAX` degrades safely to `AtLeastPow2(384)`
    // without panicking or wrapping.
    let max_u384 = crate::exact::U384::ZERO
        .checked_add(crate::exact::U384::ONE.shl(383))
        .expect("2^383")
        .add(
            crate::exact::U384::ONE
                .shl(383)
                .sub(crate::exact::U384::ONE),
        );
    let added = crate::mesh::CellCount::from_u384(max_u384).add_usize(1);
    assert_eq!(added, crate::mesh::CellCount::at_least_pow2(384));

    // A `1 x 1` unbounded square at `aspect = 5 * 2^-200` requires exactly
    // `ceil(2^200 / 5)^2 ~ 1.0329e119` cells (> `2^394`); both overflow
    // multiplication and diagnostic formatting must report a provable lower
    // bound (`2^394`), never exceeding the true count.
    let unit = [rect(0, 0, 1, 1)];
    let tiny_aspect = 5.0 * 2.0_f64.powi(-200);
    let unit_u = build_piece_union(&unit, &mut DiagonalBudget::default()).expect("unit union");
    let unit_f = build_piece_features(&unit_u, &[], &[], &[], None, 3, 1).expect("unit feat");
    let unit_qt = build_quadtree(&unit_u, &unit_f, None, tiny_aspect, 1, 3, None).expect("unit qt");
    match crate::mesh::clip_and_build_mesh(&unit_qt, &unit_f, 1, false, false) {
        Err(crate::mesh::MeshError::Memory(
            err @ crate::mesh::MeshMemoryError::Cells { most, counted, .. },
        )) => {
            assert_eq!(most, 1);
            assert_eq!(counted, crate::mesh::CellCount::at_least_pow2(394));
            let msg = err.format_standalone();
            assert!(msg.contains("at least 2^394 cells"), "{msg}");
        }
        Err(other) => panic!("expected provable 2^394 lower-bound refusal, got {other:?}"),
        Ok(_) => panic!("expected Cells refusal at most = 1"),
    }

    // Direct exact 384-bit numerator boundary check: `long_s = 4` (`bit_len = 3`),
    // `short_s = 12`, `aspect = 2^-381` gives numerator `4 << 381 = 2^383`
    // (`bit_len = 384 <= 384`), taking the exact division branch and returning
    // `CellCount::Exact(ceil(2^383 / 12))` = `CellCount::Exact((2^381 + 1) / 3)`.
    let expected_exact_384 = crate::exact::U384::ONE
        .shl(383)
        .div_ceil(crate::exact::U384::from_u64(12));
    assert_eq!(
        expected_exact_384.mul(crate::exact::U384::from_u64(3)),
        crate::exact::U384::ONE
            .shl(381)
            .add(crate::exact::U384::ONE)
    );
    assert_eq!(
        crate::mesh::clip::exact_divisions(
            crate::exact::U384::from_u64(4),
            crate::exact::U384::from_u64(12),
            2.0_f64.powi(-381),
        )
        .expect("exact 384-bit division"),
        crate::mesh::CellCount::from_u384(expected_exact_384)
    );

    // Past 384-bit numerator headroom, the unit square (`scaled side = 4`) at
    // `aspect = 2^-382` takes the tightened power-of-two `denom_base` lower-bound
    // branch (`2^382` per axis -> `2^764` product), and subnormal
    // `f64::from_bits(1)` (`2^-1074`) produces a cell-budget refusal (`2^2148`)
    // rather than float `Overflow`.
    for (asp, expected_exp) in [(2.0_f64.powi(-382), 764u32), (f64::from_bits(1), 2148u32)] {
        let qt = build_quadtree(&unit_u, &unit_f, None, asp, 1, 3, None).expect("unit qt");
        match crate::mesh::clip_and_build_mesh(&qt, &unit_f, 1, false, false) {
            Err(crate::mesh::MeshError::Memory(
                err @ crate::mesh::MeshMemoryError::Cells { most, counted, .. },
            )) => {
                assert_eq!(most, 1);
                assert_eq!(counted, crate::mesh::CellCount::at_least_pow2(expected_exp));
                let msg = err.format_standalone();
                assert!(
                    msg.contains(&format!("at least 2^{expected_exp} cells")),
                    "{msg}"
                );
            }
            Err(other) => {
                panic!("expected Cells(2^{expected_exp}) for aspect={asp:e}, got {other:?}")
            }
            Ok(_) => panic!("expected Cells refusal for aspect={asp:e}"),
        }
    }
}

/// `ExactCoord::span_f64` subtracts rational endpoints exactly in `S384` before
/// rounding to `f64`, so tiny positive spans whose `i128` cross-products
/// overflow stay strictly positive and bit-for-bit invariant under reflection.
#[test]
fn exact_coord_span_f64_stays_positive_and_reflection_invariant_on_wide_cross_products() {
    use crate::mesh::coords::ExactCoord;

    // `H = 4_200_105`, `q = 40_001`, `f = H + 2^-40`:
    // `lo = 3H - 2^-40 - f / q` and `hi = 3H - 2^-40 - (f - 2 * 2^-40) / q`
    // have exact span `(2 * 2^-40) / q = 2^-39 / 40_001 ~ 4.54736e-17`, while
    // `hi.num * lo.den` overflows `i128` when reduced denominators differ.
    let h: i128 = 4_200_105;
    let q: i128 = 40_001;
    let scale: i128 = 1i128 << 40;
    let f_scaled: i128 = h * scale + 1;
    let base_scaled: i128 = 3 * h * scale - 1;
    let den_common: i128 = q * scale;
    let lo_num = base_scaled * q - f_scaled;
    let hi_num = base_scaled * q - (f_scaled - 2);
    // Reduce `lo` and `hi` by gcd so `lo.den != hi.den` and `hi.num * lo.den`
    // overflows `i128`, exercising the `S384` exact subtraction path.
    let lo = ExactCoord::from_ratio(lo_num, den_common);
    let hi = ExactCoord::from_ratio(hi_num, den_common);
    assert_ne!(lo.den, hi.den);
    assert!(hi.num.checked_mul(lo.den).is_none());

    let span_orig = ExactCoord::span_f64(lo, hi);
    assert!(
        span_orig > 0.0,
        "exact span must remain strictly positive, got {span_orig:e}"
    );
    let expected = 2.0_f64.powi(-39) / (q as f64);
    assert!(
        (span_orig - expected).abs() <= expected * 1e-15,
        "span_orig={span_orig:e}, expected={expected:e}"
    );

    // Reflect both endpoints about `4H` (`x -> 8H - x`): the reflected span
    // must match bit-for-bit.
    let eight_h = 8 * h;
    let r_lo = ExactCoord::from_ratio(eight_h * hi.den - hi.num, hi.den);
    let r_hi = ExactCoord::from_ratio(eight_h * lo.den - lo.num, lo.den);
    let span_refl = ExactCoord::span_f64(r_lo, r_hi);
    assert_eq!(
        span_orig.to_bits(),
        span_refl.to_bits(),
        "reflected span drifted: orig={span_orig:e} vs refl={span_refl:e}"
    );
    assert_eq!(
        ExactCoord::span_f64(hi, lo).to_bits(),
        (-span_orig).to_bits()
    );
    assert_eq!(ExactCoord::span_f64(lo, lo), 0.0);
}
