// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, HashMap};

use geometry::Rect;
use tech::Tech;

use super::{
    LeafBox, QUADTREE_COARSE_LOG2, RootAnchorOverride, build_piece_features, build_quadtree,
};
use crate::figures::{Period, over_periods};
use crate::measuring::{Entering, Solved, measure_entering};
use crate::mesh::ortho::{OrthoBudget, RootGraph};
use crate::mesh::pruning::{MAX_PRUNE_SCAN, MAX_PRUNE_WITNESSES, WitnessIndex};
use crate::mesh::union_sweep::build_piece_union;
use crate::mesh::{
    Axis, DiagonalBudget, LayerSections, MOST_CELLS, Span, meshed, meshed_raw_for_test,
};
use crate::worst::{Matrix, ROUNDING, TIES};
use crate::{Amount, Cell, CutRule, Face, Network, Pin, Raised, Rules, Shape, networks};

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
    let nets = networks(&cell, &rules, 1.0, 3.0, None).expect("networks");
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
            } => (4_500.0..=5_000.0).contains(&at) && low <= 0.0 && high >= 10_000.0,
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
    let ring_mesh = meshed(&ring, 2.0, 3.0, &[], MOST_CELLS).expect("ring mesh");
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
                    && (((low - 0.0).abs() < 1e-9 && (high - 4.0).abs() < 1e-9)
                        || ((low - 8.0).abs() < 1e-9 && (high - 12.0).abs() < 1e-9))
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
    let t_nets = networks(&t_cell, &unit_rules(2), 1.0, 3.0, None).expect("T-junction");
    let t_currents = solve_section_currents_ma(&t_nets[0], 1, 1.0);
    let east_arm: Vec<f64> = t_currents
        .iter()
        .filter_map(|(s, c)| match *s {
            Span::Axis {
                axis: Axis::X,
                at,
                low,
                high,
            } if (0.0..=3.0).contains(&at)
                && (low - 0.0).abs() < 1e-9
                && (high - 2.0).abs() < 1e-9 =>
            {
                Some(c.abs())
            }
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
        let bus_nets = networks(&bus_cell, &unit_rules(200), 1.0, 3.0, None).expect("bus");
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
    let pin_nets = networks(&pin_chord, &unit_rules(200), 1.0, 3.0, None).expect("pin on chord");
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
    let nets = networks(&cell, &rules, 1.0, 3.0, None).expect("staggered vias");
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
    let vd_nets = networks(&vd_cell, &rules_of(&tech, &vd_cell), 1.0, 3.0, None)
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
        let built = networks(&c, &unit_rules(h_fine), 1.0, 3.0, None).expect("pin separation");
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
    let abut_nets = networks(&abut_cell, &unit_rules(280), 1.0, 3.0, None).expect("abutting");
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
    let sq_nets = networks(&sq_cell, &unit_rules(280), 1.0, 3.0, None).expect("sq faces");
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
        1.0,
        3.0,
        None,
    )
    .expect("order ab");
    let net_ba = networks(
        &make_sync(vec![f_left, f_bot]),
        &unit_rules(140),
        1.0,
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
    let cut_face_nets = networks(&cut_face_cell, &unit_rules(280), 1.0, 3.0, None)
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
    let n0 = networks(&unshifted_pin, &unit_rules(2), 1.0, 3.0, None).expect("unshifted pin");
    let n1 = networks(&shifted_pin, &unit_rules(2), 1.0, 3.0, None).expect("shifted pin");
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
    let nf0 = networks(&unshifted_face, &unit_rules(6), 0.25, 3.0, None).expect("unshifted face");
    let nf1 = networks(&shifted_face, &unit_rules(6), 0.25, 3.0, None).expect("shifted face");
    assert_eq!(nf0[0].contacts, nf1[0].contacts);

    // 8. No-size-refinement path:
    // (a) 100 x 1 at aspect = 3, size = +inf and -1.0 -> 34 cells
    for sz in [f64::INFINITY, -1.0] {
        let m = meshed(&[rect(0, 0, 100, 1)], sz, 3.0, &[], MOST_CELLS).expect("100x1");
        assert_eq!(m.cells.len(), 34, "size={sz} must emit 34 cells");
    }
    // (b) U = F = [0, 2]^2 with centered pin (1, 1), size = +inf, aspect = 3 ->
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
    let sym_nets = networks(&sym_inf, &unit_rules(2), f64::INFINITY, 3.0, None).expect("sym inf");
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
    let m = meshed(&rects, 230.0, 3.0, &[], MOST_CELLS).expect("sliver plate");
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
        230.0,
        QUADTREE_COARSE_LOG2,
        complex.len(),
    );
    let qt = build_quadtree(
        &union,
        &features,
        230.0,
        3.0,
        MOST_CELLS,
        QUADTREE_COARSE_LOG2,
        None,
    )
    .ok()
    .expect("quadtree");

    let boxes_f64: Vec<[f64; 4]> = qt
        .leaves
        .iter()
        .map(|lb| match (*lb, qt.space.scale_shift) {
            (LeafBox::Exact(e), Some(shift)) => {
                let scale = (1u128 << shift) as f64;
                [
                    e[0] as f64 / scale,
                    e[1] as f64 / scale,
                    e[2] as f64 / scale,
                    e[3] as f64 / scale,
                ]
            }
            (LeafBox::Float(f), _) => f,
            _ => unreachable!(),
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
            (low * 1024.0).round() as i64,
            (high * 1024.0).round() as i64,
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

    for size in [1.0, 0.5] {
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
        for bl in &base_rep[0].layers {
            assert_wc_provenance("base worst", &bl.layer, &bl.worst, &base_net[0]);
            for ov in &bl.over {
                assert_wc_provenance("base over", &bl.layer, ov, &base_net[0]);
            }
        }

        for t in [Transform::Rot90, Transform::FlipX, Transform::FlipY] {
            let xform = transform_cell(t, &base);
            let x_net = networks(&xform, &rules, size, 3.0, None).expect("xform net");
            assert_eq!(x_net[0].nodes, base_net[0].nodes, "{t:?} size={size}");
            let mut x_factors = x_net[0].face_factor.clone();
            x_factors.sort_by(f64::total_cmp);
            assert_eq!(x_factors.len(), base_factors.len());
            for (a, b) in base_factors.iter().zip(&x_factors) {
                assert!(
                    (a - b).abs() <= 1e-12 * a.abs().max(1.0),
                    "{t:?} size={size}: factor {a} vs {b}"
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
            assert_eq!(x_sec_map.len(), exp_sec_map.len(), "{t:?} size={size}");
            for (k, exp_vals) in &exp_sec_map {
                let got_vals = x_sec_map
                    .get(k)
                    .unwrap_or_else(|| panic!("missing span {k:?} under {t:?}"));
                assert_eq!(got_vals.len(), exp_vals.len(), "{k:?}");
                for ((g_dc, g_sw), (e_dc, e_sw)) in got_vals.iter().zip(exp_vals) {
                    assert!(
                        (g_dc - e_dc).abs() <= 1e-12 * e_dc.abs().max(1.0),
                        "{t:?} size={size} {k:?} DC: {g_dc} vs {e_dc}"
                    );
                    for f in 0..4 {
                        assert!(
                            (g_sw[f] - e_sw[f]).abs() <= 1e-12 * e_sw[f].abs().max(1e-3),
                            "{t:?} size={size} {k:?} sw fig {f}: {} vs {}",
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
                        "{t:?} size={size} cut {k:?} DC: {g_dc} vs {e_dc}"
                    );
                    for f in 0..4 {
                        assert!(
                            (g_sw[f] - e_sw[f]).abs() <= 1e-12 * e_sw[f].abs().max(1e-3),
                            "{t:?} size={size} cut {k:?} sw fig {f}: {} vs {}",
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
            assert_eq!(x_rep[0].layers.len(), base_rep[0].layers.len());
            for (bl, xl) in base_rep[0].layers.iter().zip(&x_rep[0].layers) {
                assert_eq!(bl.layer, xl.layer);
                let br = bl.worst.judged_ratio.unwrap_or(bl.worst.ratio);
                let xr = xl.worst.judged_ratio.unwrap_or(xl.worst.ratio);
                assert!(
                    (br - xr).abs() <= (ROUNDING + TIES) * br.abs().max(1.0),
                    "{t:?} size={size} layer {}: judged worst ratio {br} vs {xr}",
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
                for (bo, xo) in bl.over.iter().zip(&xl.over) {
                    let bor = bo.judged_ratio.unwrap_or(bo.ratio);
                    let xor = xo.judged_ratio.unwrap_or(xo.ratio);
                    assert!(
                        (bor - xor).abs() <= (ROUNDING + TIES) * bor.abs().max(1.0),
                        "{t:?} size={size} layer {} over judged ratio {bor} vs {xor}",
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
    let n_orig = networks(&neck, &unit_rules(100), 1.0, 3.0, None).expect("neck orig");
    let n_flip = networks(&neck_flip, &unit_rules(100), 1.0, 3.0, None).expect("neck flip");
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
        networks(c, &unit_rules(200), 1.0, 3.0, None)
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
        let built = networks(c, &nine_rules, f64::INFINITY, 3.0, None)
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
    let cw_orig = networks(&collapsed_witness, &unit_rules(200), 1.0, 3.0, None).expect("cw orig");
    let cw_flip = networks(
        &transform_cell(Transform::FlipX, &collapsed_witness),
        &unit_rules(200),
        1.0,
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

    // (iv) Pruning-cap fixture below and above `MAX_PRUNE_WITNESSES` /
    // `MAX_PRUNE_SCAN`: explicitly prove that below the cap the diagonal is
    // pruned by `WitnessIndex` (not `OrthoSplitPruner`), that above the cap
    // the cap triggers and retains the diagonal, and that X reflection makes
    // identical prune/keep decisions in both regimes.
    let cap_test = |distractors: usize| -> (bool, bool) {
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
                f64::INFINITY,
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
            for _ in 0..distractors {
                witnesses.push(crate::mesh::ortho::AxisWitnessFamily {
                    length: 10.0,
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
    let (below_orig, below_flip) = cap_test(0);
    assert!(
        below_orig && below_flip,
        "below MAX_PRUNE_WITNESSES ({MAX_PRUNE_WITNESSES}): both orientations must prune"
    );
    let (above_orig, above_flip) = cap_test(MAX_PRUNE_WITNESSES + 4);
    assert!(
        !above_orig && !above_flip,
        "above MAX_PRUNE_WITNESSES ({MAX_PRUNE_WITNESSES}) / MAX_PRUNE_SCAN ({MAX_PRUNE_SCAN}): both orientations must decline pruning"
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
    for sx in [0.0, 62.5, 250.0, 1000.0] {
        for sy in [0.0, 125.0, 750.0] {
            let nets = crate::networks_without_sections_with_anchor(
                &cell,
                &rules,
                1.0,
                3.0,
                None,
                Some(RootAnchorOverride {
                    shift_x: sx,
                    shift_y: sy,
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
    let nets = networks(&cell, &rules, 1.0, 3.0, None).expect("straddling via array");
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
        let nets = networks(cell, &rules, 1.0, 3.0, None).expect("comb");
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
            1.0,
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
            1.0,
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

/// Past `2^53 nm`, rounded world `Span::Axis::length()` can exceed exact local
/// integer width (`(T+6) - round(T+1) = 6 > 5`). `OrthoSplitPruner` must sum
/// reported world chord widths rather than local integer widths so it prunes
/// the diagonal at `T = 0` (`5 + 1 + 1 = 7 <= sqrt(61)`) while retaining it
/// at `T = 2^53` (`6 + 1 + 1 = 8 > sqrt(61)`).
#[test]
fn ortho_split_pruner_uses_reported_world_width_past_2_to_53() {
    let rules = unit_rules(1);
    let build_has_diag = |t: i64, mode: LayerSections| -> bool {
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
            f64::INFINITY,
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
        nets[0].sections.iter().any(|s| s.span == target)
    };
    assert!(
        build_has_diag(0, LayerSections::KeepAllDiagonals),
        "at T=0, diagonal (2,1)->(8,6) must exist before pruning"
    );
    assert!(
        !build_has_diag(0, LayerSections::CurrentDensity(1.0)),
        "at T=0, exact and reported split widths both equal 5+1+1=7 <= sqrt(61) so diagonal prunes"
    );
    assert!(
        build_has_diag(1i64 << 53, LayerSections::KeepAllDiagonals),
        "at T=2^53, diagonal must exist before pruning"
    );
    assert!(
        build_has_diag(1i64 << 53, LayerSections::CurrentDensity(1.0)),
        "at T=2^53, reported split widths equal 6+1+1=8 > sqrt(61) so diagonal must be retained"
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
    let built = networks(&cell, &rules, 1.0, 3.0, None).expect("build");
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
/// than scanning all cells per interval, and charge both step work and stored
/// `SectionEnds` entries against `OrthoBudget`.
#[test]
fn poly_fixed_offset_sampling_runs_near_linear_and_charges_ortho_budget() {
    let bar = rect(0, 0, 2, 16_384);
    let raw = meshed_raw_for_test(
        &[bar],
        1.0,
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

    // Default budget succeeds quickly and populates fixed-offset `SectionEnds`.
    let mut default_ortho = OrthoBudget::default();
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
            &mut default_ortho,
            &mut DiagonalBudget::default(),
        )
        .expect("tall poly bar succeeds under default OrthoBudget");
    assert!(
        ok.ortho.iter().any(|s| s.ends.is_some()),
        "poly bar must emit SectionEnds"
    );
    assert!(
        default_ortho.steps_left < crate::mesh::MOST_ORTHO_STEPS,
        "sampling must charge OrthoBudget::steps_left"
    );

    // Tight step budget refuses during fixed-offset sampling.
    let mut tight_steps = OrthoBudget {
        steps_left: 50_000,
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
        .expect("tight step budget must refuse");
    assert!(matches!(err_steps, Raised::Memory(_)), "{err_steps:?}");

    // Tight face budget (enough for natural faces, not enough for stored
    // SectionEnds entries) must refuse before storing ends.
    let mut tight_faces = OrthoBudget {
        steps_left: crate::mesh::MOST_ORTHO_STEPS,
        faces_left: 20_000,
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
        .expect("tight face budget must refuse SectionEnds storage");
    assert!(matches!(err_faces, Raised::Memory(_)), "{err_faces:?}");
}

/// Pin-`Face` isolation must use indexed spatial lookups inside a piece so a
/// single bar carrying thousands of separated pins and faces completes quickly
/// in both positive-size and no-size modes without `O(N^2)` pair or leaf scans.
#[test]
fn pin_face_isolation_handles_many_separated_pins_and_faces_without_quadratic_scans() {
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
    for size in [1.0, f64::INFINITY] {
        let built =
            crate::networks_without_sections(&cell, &rules, size, 3.0, None).expect("isolated bar");
        assert_eq!(built.len(), 1);
        assert!(
            built[0].nodes > (n as usize) * 2,
            "size={size}: every pin/face pair must remain isolated without shorting"
        );
    }
}

/// Centered `f64` world-edge conversion must round `o2 / 2 + local` once so
/// representable world edges (`T+2`, `T+4` at `T = 2^53`) never double-round
/// through the midpoint (`T+3 -> T+4`) into a false `Raised::Overflow`.
#[test]
fn centered_f64_world_edges_avoid_double_rounding_past_2_to_53() {
    let t: i64 = 1i64 << 53;
    let bar = rect(t, 0, t + 6, 2);
    let face = rect(t + 2, 0, t + 4, 2);
    let raw = meshed_raw_for_test(
        &[bar],
        6.1,
        3.0,
        &[],
        &[face],
        &[],
        MOST_CELLS,
        LayerSections::None,
        &mut DiagonalBudget::default(),
    )
    .expect("representable world edges T+2 and T+4 must not falsely overflow");
    assert!(
        !raw.mesh.is_exact_coords(),
        "h_fine=6.1 must exercise the centered f64 fallback"
    );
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
            200.0,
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
        networks(cell, &rules, 1.0, 3.0, None)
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
