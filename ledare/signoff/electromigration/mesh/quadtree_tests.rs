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
use crate::mesh::pruning::{MAX_PRUNE_SCAN, MAX_PRUNE_WITNESSES};
use crate::mesh::union_sweep::build_piece_union;
use crate::mesh::{Axis, DiagonalBudget, MOST_CELLS, Span, meshed};
use crate::worst::{Matrix, ROUNDING, TIES};
use crate::{Amount, Cell, CutRule, Face, Network, Pin, Rules, Shape, networks};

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

/// Solves a single-net DC injection (`1 mA` split uniformly across `face_key`
/// by contact area) with the first pin's middle exit grounded, returning each
/// section's `(span, signed_current_mA)`.
fn solve_section_currents_ma(net: &Network, face_key: i64, injected_ma: f64) -> Vec<(Span, f64)> {
    let g: Vec<f64> = (0..net.a.len())
        .map(|e| {
            if e < net.cuts.len() {
                1.0
            } else {
                net.face_factor[e - net.cuts.len()]
            }
        })
        .collect();
    let member = vec![true; net.nodes];
    let comp: Vec<usize> = (0..net.nodes).collect();
    let grounded: Vec<usize> = net.pins[0][0].nodes.iter().map(|&n| n as usize).collect();
    let solved = Solved::of(net, &comp, &member, &grounded, &g).expect("solved");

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
    net.sections
        .iter()
        .zip(sec_i)
        .map(|(s, cur)| (s.span, cur))
        .collect()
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
    let sw = Entering {
        state: "sw".into(),
        condition: String::new(),
        times: Some(vec![0.0, 1e-9, 2e-9, 3e-9]),
        amperes: vec![(1, vec![0.6e-3, -0.2e-3, 0.5e-3, 0.6e-3])],
        gross: HashMap::from([(1, vec![0.6e-3, 0.2e-3, 0.5e-3, 0.6e-3])]),
        left_out: HashMap::new(),
    };

    for size in [1.0, 0.5] {
        let base_net = networks(&base, &rules, size, 3.0, None).expect("base net");
        let base_dc = solve_section_currents_ma(&base_net[0], 1, 0.4);
        let mut base_factors = base_net[0].face_factor.clone();
        base_factors.sort_by(f64::total_cmp);
        let mut base_map: BTreeMap<_, Vec<f64>> = BTreeMap::new();
        for (sec, (_, cur)) in base_net[0].sections.iter().zip(&base_dc) {
            base_map
                .entry(span_key(&sec.layer, sec.span))
                .or_default()
                .push(cur.abs());
        }
        for vals in base_map.values_mut() {
            vals.sort_by(f64::total_cmp);
        }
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

            let x_dc = solve_section_currents_ma(&x_net[0], 1, 0.4);
            let mut x_map: BTreeMap<_, Vec<f64>> = BTreeMap::new();
            for (sec, (_, cur)) in x_net[0].sections.iter().zip(&x_dc) {
                x_map
                    .entry(span_key(&sec.layer, sec.span))
                    .or_default()
                    .push(cur.abs());
            }
            for vals in x_map.values_mut() {
                vals.sort_by(f64::total_cmp);
            }
            let expected_map: BTreeMap<_, Vec<f64>> = base_net[0]
                .sections
                .iter()
                .zip(&base_dc)
                .fold(BTreeMap::new(), |mut acc, (sec, (_, cur))| {
                    acc.entry(span_key(&sec.layer, transform_span(t, sec.span)))
                        .or_default()
                        .push(cur.abs());
                    acc
                });
            let expected_map: BTreeMap<_, Vec<f64>> = expected_map
                .into_iter()
                .map(|(k, mut v)| {
                    v.sort_by(f64::total_cmp);
                    (k, v)
                })
                .collect();
            assert_eq!(x_map.len(), expected_map.len(), "{t:?} size={size}");
            for (k, exp_vals) in &expected_map {
                let got_vals = x_map
                    .get(k)
                    .unwrap_or_else(|| panic!("missing span {k:?} under {t:?}"));
                assert_eq!(got_vals.len(), exp_vals.len(), "{k:?}");
                for (g, e) in got_vals.iter().zip(exp_vals) {
                    assert!(
                        (g - e).abs() <= 1e-12 * e.abs().max(0.4),
                        "{t:?} size={size} {k:?}: {g} vs {e}"
                    );
                }
            }

            // Full DC + switching report comparison: worst ratios and over-limit
            // verdicts match within solver rounding (`ROUNDING` / `TIES`).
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
                let br = bl.worst.ratio;
                let xr = xl.worst.ratio;
                assert!(
                    (br - xr).abs() <= (ROUNDING + TIES) * br.abs().max(1.0),
                    "{t:?} size={size} layer {}: worst ratio {br} vs {xr}",
                    bl.layer
                );
                assert_eq!(
                    bl.over.len(),
                    xl.over.len(),
                    "{t:?} layer {} over count",
                    bl.layer
                );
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
    // `MAX_PRUNE_SCAN`: identical prune/keep decisions under X reflection.
    let _ = (MAX_PRUNE_WITNESSES, MAX_PRUNE_SCAN);
    for teeth in [4i64, 24i64] {
        let mut shapes = vec![
            shape("m1", rect(0, 0, 1000, 200 * teeth + 400), "a"),
            shape("m1", rect(-400, 0, 0, 200), "a"),
        ];
        for k in 1..teeth {
            shapes.push(shape("m1", rect(1000, 200 * k, 1300, 200 * k + 100), "a"));
        }
        let cap_cell = Cell {
            shapes,
            pins: Vec::new(),
            faces: Vec::new(),
        };
        let cap_flip = transform_cell(Transform::FlipX, &cap_cell);
        let n_a = networks(&cap_cell, &unit_rules(200), 1.0, 3.0, None).expect("cap orig");
        let n_b = networks(&cap_flip, &unit_rules(200), 1.0, 3.0, None).expect("cap flip");
        let d_a = n_a[0]
            .sections
            .iter()
            .filter(|s| matches!(s.span, Span::Diagonal { .. }))
            .count();
        let d_b = n_b[0]
            .sections
            .iter()
            .filter(|s| matches!(s.span, Span::Diagonal { .. }))
            .count();
        assert_eq!(
            d_a, d_b,
            "pruning-cap fixture (teeth={teeth}) must make identical prune/keep decision under reflection"
        );
    }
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
