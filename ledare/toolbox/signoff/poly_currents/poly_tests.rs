// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use em_network::{Axis, CutRule, Face, MeshSize, Pin, Section, Shape, Span};
use geometry::Rect;

use super::*;

/// gf180mcuD's descriptor, of the test's runfiles.
fn gf180() -> pdk_rust_proto::ledare::Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// The length of the fixture's run of poly, 40 of its widths, in nm.
const LENGTH: i64 = 7200;

/// The fixture's run's width, gf180mcuD's least width of poly, in nm.
const WIDTH: i64 = 180;

/// A run of net a's poly, `WIDTH` wide and `LENGTH` long, with a contact
/// up to m1 at each end: the left one's m1 joined to a contacted
/// diffusion, the region where the current enters, and the right one's m1
/// a pin, where `pinned`, so that the run carries it all (fixtures.py's
/// `poly_fixture`); and the diffusion's region.
fn run(pinned: bool) -> (Cell, i64) {
    let mut shapes: Vec<(&str, Rect)> = Vec::new();
    for x in [0, LENGTH] {
        shapes.push(("poly", rect(x - 200, -200, x + 200, 200)));
        shapes.push(("contact", rect(x - 110, -110, x + 110, 110)));
        shapes.push(("m1", rect(x - 200, -200, x + 200, 200)));
    }
    shapes.push(("poly", rect(0, -WIDTH / 2, LENGTH, WIDTH / 2)));
    let region = shapes.len() as i64;
    shapes.push(("diff", rect(-3145, -145, -2855, 145)));
    shapes.push(("nplus", rect(-3345, -345, -2655, 345)));
    shapes.push(("contact", rect(-3110, -110, -2890, 110)));
    shapes.push(("m1", rect(-3200, -200, 200, 200)));
    let net = |layer: &str| if layer == "nplus" { "" } else { "a" };
    let cell = Cell {
        shapes: (shapes.iter())
            .map(|(layer, r)| Shape {
                layer: (*layer).into(),
                rect: *r,
                net: net(layer).into(),
            })
            .collect(),
        pins: if pinned {
            vec![Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: rect(LENGTH - 200, -200, LENGTH + 200, 200),
            }]
        } else {
            Vec::new()
        },
        faces: Vec::new(),
    };
    (cell, region)
}

/// network.py's `_rules` of `tech` and the cell's shapes, poly meshed.
fn rules_of(tech: &Tech, cell: &Cell) -> Rules {
    let mut wires: Vec<String> = tech.wires().into_iter().map(String::from).collect();
    if !wires.iter().any(|w| w == POLY) {
        wires.push(POLY.to_string());
    }
    let mut cuts = HashMap::new();
    for shape in cell.shapes.iter().filter(|s| !s.net.is_empty()) {
        if tech.is_cut(&shape.layer) {
            let cut = tech.cut(&shape.layer).expect("a cut");
            cuts.insert(
                shape.layer.to_string(),
                CutRule {
                    below: cut.below.clone(),
                    above: cut.above.clone(),
                    space_nm: cut.space_nm,
                    array_space_nm: cut.array_space_nm,
                },
            );
        }
    }
    let min_width_nm = (wires.iter())
        .map(|w| (w.clone(), tech.layer(w).expect("a wire").min_width_nm))
        .collect();
    Rules {
        wires,
        node_layers: tech::NODE_LAYERS.iter().map(|l| l.to_string()).collect(),
        cuts,
        min_width_nm,
    }
}

/// What enters each of `amperes`' regions at DC state `state`, each its
/// size the same.
fn at(state: &str, amperes: &[(i64, f64)]) -> Entering {
    Entering {
        state: state.to_string(),
        condition: String::new(),
        times: None,
        amperes: amperes.iter().map(|(r, a)| (*r, vec![*a])).collect(),
        gross: amperes.iter().map(|(r, a)| (*r, vec![a.abs()])).collect(),
        left_out: HashMap::new(),
    }
}

/// Poly's sheets of the tests, 7 ohms a square, 8 at its high resistances
/// and 6 at its low.
const SHEETS: Sheets = Sheets {
    typical: 7.0,
    high: 8.0,
    low: 6.0,
};

/// `cell` measured on gf180mcuD at `states`, held as `held` says.
fn measured(
    cell: &Cell,
    held: &[(String, String)],
    states: &[Entering],
) -> Result<(Vec<Run>, Vec<Problem>), Refused> {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    measure_poly_entering(
        cell,
        held,
        &rules_of(&tech, cell),
        &tech,
        states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
    )
}

/// The run that carries the most current per um of `runs`.
fn worst(runs: &[Run]) -> &Run {
    (runs.iter())
        .max_by(|a, b| a.ma_per_um.total_cmp(&b.ma_per_um))
        .expect("a run")
}

/// The run carries all that enters the net, 1 mA through its 0.18 um,
/// whichever its resistances and exit, so that the first of each names
/// it; its drop is the most at the high resistances, about the sheet's
/// resistance times its squares, and the exits name the first that gave
/// it.
#[test]
fn a_run_carries_what_enters_its_net() {
    let (cell, region) = run(true);
    let (runs, problems) = measured(&cell, &[], &[at("on", &[(region, 1e-3)])]).expect("measured");
    assert!(problems.is_empty(), "{problems:?}");
    let found = worst(&runs);
    assert_eq!(found.net, "a");
    assert_eq!(found.width_um, 0.18);
    assert_eq!(found.narrowest_um, 0.18);
    let expected = 1.0 / 0.18;
    assert!(
        (found.ma_per_um - expected).abs() <= 1e-9 * expected,
        "{}",
        found.ma_per_um
    );
    assert!((found.ma() - 1.0).abs() <= 1e-9, "{}", found.ma());
    assert_eq!(
        (found.at, found.resistances, found.exit.as_str()),
        (
            0,
            "typical",
            "pin m1 (7, -0.2)-(7.4, 0.2) um alone, at its middle"
        )
    );
    // The first of the run's tied cross-sections, at the left pad's edge,
    // which it crosses too.
    assert_eq!(
        found.shapes,
        [rect(-200, -200, 200, 200), rect(0, -90, 7200, 90)].map(|r| r.to_string())
    );
    assert_eq!((found.x_um, found.y_um), (0.2, 0.0));
    assert_eq!(
        (found.instance.as_str(), found.instance_net.as_str()),
        ("", "")
    );
    // The run's squares between its ends, at 8 ohms a square, of 1 mA.
    let most = 8.0 * (LENGTH as f64 / WIDTH as f64) * 1e-3 * 1e3;
    assert!(
        found.drop_mv > 0.5 * most && found.drop_mv < 1.1 * most,
        "{} of {most}",
        found.drop_mv
    );
    assert_eq!(found.drop_at, Some(0));
    assert_eq!(found.drop_resistances, "high");
    // The judged figure is a tied cross-section's, within the solve's
    // rounding of the named one's.
    let (judged, _) = found.judged();
    assert!((judged - found.ma_per_um).abs() <= 1e-9 * judged);
}

/// A state that puts a solver's rounding more through the run than an
/// earlier one is judged, and the earlier, tied with it, names the run,
/// which gives the judged figure apart.
#[test]
fn tied_states_name_a_run_and_its_judged_figures_hold_it() {
    let (cell, region) = run(true);
    let states = [
        at("first", &[(region, 1e-3)]),
        at("second", &[(region, 1e-3 * (1.0 + 5e-8))]),
    ];
    let (runs, _) = measured(&cell, &[], &states).expect("measured");
    let found = worst(&runs);
    assert_eq!(states[found.at].state, "first");
    let judged = found.judged_ma_per_um.expect("the judged figure, apart");
    assert!(judged > found.ma_per_um);
    assert_eq!(found.judged().0, judged);
    // The drops, tied too, name the first state; the judged one is the
    // second's.
    assert_eq!(found.drop_at, Some(0));
    assert!(found.judged_drop_mv.expect("the judged drop") > found.drop_mv);
}

/// A piece of metal and poly that no pin leads out of: its current, which
/// doesn't add up to nothing, a problem in the Python's words; what enters
/// leaves where it enters, so that nothing runs through the poly. Of no
/// current, neither.
#[test]
fn a_piece_that_no_pin_leads_out_of() {
    let (cell, region) = run(false);
    let states = [at("on", &[(region, 1e-3)])];
    let (runs, problems) = measured(&cell, &[], &states).expect("measured");
    assert!(runs.is_empty(), "{runs:?}");
    let words: Vec<String> = problems.iter().map(|p| p.words(&states)).collect();
    assert_eq!(
        words,
        ["on: 1000 uA enters a piece of a's metal and poly that no pin leads out of"]
    );
    assert_eq!((problems[0].at, problems[0].left), (0, 1e-3));
    let (runs, problems) = measured(&cell, &[], &[at("on", &[(region, 0.0)])]).expect("measured");
    assert!(runs.is_empty() && problems.is_empty());
    let (runs, problems) = measured(&cell, &[], &[]).expect("measured");
    assert!(runs.is_empty() && problems.is_empty());
}

/// Holders of fewer shapes than the cell's: Python's IndexError, as
/// network.py's `_network_of` looked a shape's up; of every shape, a
/// placed cell's run names it.
#[test]
fn holders_of_fewer_shapes_than_the_cell_s() {
    let (cell, region) = run(true);
    let states = [at("on", &[(region, 1e-3)])];
    let held = [("X1".to_string(), "n".to_string())];
    let found = measured(&cell, &held, &states);
    assert!(
        matches!(&found, Err(Refused::Raised(Raised::Index(words))) if words == "list index out of range"),
        "{found:?}"
    );
    let all = vec![("X1".to_string(), "n".to_string()); cell.shapes.len()];
    let (runs, _) = measured(&cell, &all, &states).expect("measured");
    let found = worst(&runs);
    assert_eq!(
        (found.instance.as_str(), found.instance_net.as_str()),
        ("X1", "n")
    );
}

/// The rows that average each side of a cross-section's faces, as SciPy
/// stored poly.py's triplets: each cell once, its faces' shares summed,
/// sorted; a cross-section of no face, Python's ZeroDivisionError.
#[test]
fn a_cross_section_s_sides() {
    let section = Section::new(
        POLY,
        Span::Axis {
            axis: Axis::X,
            at: 0.0,
            low: 0,
            high: 1,
        },
    );
    let network = Network {
        net: "a".to_string(),
        nodes: 5,
        // A cut, then three faces: the first two from one cell.
        a: vec![4, 3, 3, 1],
        b: vec![0, 0, 2, 4],
        sections: vec![section.clone(), section.clone(), section],
        rows: vec![0, 0, 0, 0, 2, 2],
        columns: vec![2, 0, 1, 1, 0, 2],
        signs: vec![1, 1, 1, 1, 1, -1],
        ..Default::default()
    };
    let network = Network {
        cuts: vec![em_network::Cut {
            layer: "contact".to_string(),
            below: POLY.to_string(),
            implant: String::new(),
            x_nm: 0.0,
            y_nm: 0.0,
            shapes: vec![0],
        }],
        ..network
    };
    let (low, high) = averaging(&network, &[0]).expect("averaged");
    let third = 1.0 / 3.0;
    assert_eq!(low, vec![vec![(1, third), (3, third + third)]]);
    assert_eq!(high, vec![vec![(0, third), (2, third), (4, third)]]);
    assert_eq!(
        averaging(&network, &[1]),
        Err(Raised::ZeroDivision("division by zero".to_string()))
    );
    // Section 2 has face 0 (+1: a=3 -> b=0) and face 2 (-1: b=4 -> a=1).
    let (low2, high2) = averaging(&network, &[2]).expect("signed averaged");
    assert_eq!(low2, vec![vec![(3, 0.5), (4, 0.5)]]);
    assert_eq!(high2, vec![vec![(0, 0.5), (1, 0.5)]]);
}

/// NumPy's `max`, `min` and `argmax` of a column: NaN where any is, the
/// first NaN's place, else the first of the largest.
#[test]
fn numpy_s_extremes() {
    let nan = f64::NAN;
    assert_eq!(extreme(&[1.0, 3.0, 2.0], true), 3.0);
    assert_eq!(extreme(&[1.0, 3.0, 0.5], false), 0.5);
    assert!(extreme(&[1.0, nan, 2.0], true).is_nan());
    assert!(extreme(&[nan, 1.0], false).is_nan());
    assert_eq!(argmax(&[1.0, 3.0, 3.0]), Some(1));
    assert_eq!(argmax(&[1.0, nan, 3.0, nan]), Some(1));
    assert_eq!(argmax(&[]), None);
}

/// What a net's nodes carry at a state: NumPy's sum of one column pairwise,
/// of several row by row; each a sum of sizes.
#[test]
fn what_a_net_s_nodes_carry() {
    let one = vec![vec![1e-3], vec![-2e-3]];
    assert_eq!(carried(&one, 0), 3e-3);
    let two = vec![vec![1e-3, 0.0], vec![-2e-3, 5e-13]];
    assert_eq!(carried(&two, 0), 3e-3);
    assert_eq!(carried(&two, 1), 5e-13);
}

/// What the floor left out of a piece that no pin leads out of is read of
/// the piece's own nodes alone, each a row, as poly.py's `shares[on]` took
/// them, so that a net of many pieces doesn't multiply every node's row
/// for each.
#[test]
fn a_piece_s_left_out_of_its_own_nodes() {
    let feeds = Feeds::from_dense(
        vec![0, 1, 2, 3],
        vec![10, 11],
        vec![
            vec![1.0, 0.0],
            vec![0.5, 0.0],
            vec![0.0, 1.0],
            vec![0.0, 0.5],
        ],
    );
    let mut state = at("on", &[]);
    state.left_out = [(10, vec![2e-13]), (11, vec![4e-13])].into_iter().collect();
    let out = left_out_on(&feeds, &[2, 3], &[0], &[state]);
    assert_eq!(out, [vec![4e-13], vec![2e-13]]);
}

/// Three regions feeding one node, as overlapping faces do, summed in the
/// regions' order (measuring.rs's `product`), which stands in for the exact
/// sum (`exactly`) where a value isn't finite.
#[test]
fn regions_that_feed_one_node_sum_in_their_order() {
    let feeds = Feeds::from_dense(vec![0], vec![10, 11, 12], vec![vec![0.37, 0.37, 0.37]]);
    let below = f64::from_bits(1e-12f64.to_bits() - 1);
    let values = [1e-6, below, -1e-6];
    let into = product(&feeds, &[0], |_, r| values[(r - 10) as usize]);
    let ordered = ((0.0 + 0.37 * 1e-6) + 0.37 * below) + 0.37 * -1e-6;
    assert_eq!(into, [vec![ordered]]);
}

/// Three faces over one stretch of the run, as overlapping faces feed its
/// cells, `m`, a residual near 1 pA and `-m` A (the review's case): each
/// node's feed summed exactly, whatever `m`, 1 uA, 1 mA or 1 A, so that no
/// rounding of the cancelling sum decides whether the run carries 1 pA.
/// Just under it, no run, as base found; at 1.5 pA, one. Within a few ulps
/// over the floor the run's own current, solved, is held to it, as
/// poly.py's `value * length / 1e6 >= FLOOR` held it, its rounding the
/// solve's, base's own.
#[test]
fn overlapping_feeds_decide_the_floor_exactly() {
    let (mut cell, _) = run(true);
    // The run's poly, after each end's pad, contact and m1.
    let plate = 6;
    for key in [100, 101, 102] {
        cell.faces.push(em_network::Face {
            key,
            plate,
            layer: POLY.into(),
            rect: rect(600, -90, 680, 90),
        });
    }
    let below = f64::from_bits(1e-12f64.to_bits() - 1);
    for (residual, carries) in [(below, false), (1.5e-12, true)] {
        for magnitude in [1e-6, 1e-3, 1.0] {
            let states = [at(
                "on",
                &[(100, magnitude), (101, residual), (102, -magnitude)],
            )];
            let (runs, problems) = measured(&cell, &[], &states).expect("measured");
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(
                !runs.is_empty(),
                carries,
                "{residual:e} beside {magnitude:e}"
            );
        }
    }
}

/// A node's feed summed exactly: the cancelling sum's residual, which the
/// regions' order loses; a value that isn't finite, none.
#[test]
fn a_node_s_feed_summed_exactly() {
    let below = f64::from_bits(1e-12f64.to_bits() - 1);
    let values = [1e-6, below, -1e-6];
    let found = exactly(&[0.37; 3], &[0, 1, 2], |r| values[r as usize]);
    assert_eq!(found, Some(0.37 * below));
    assert_eq!(exactly(&[1.0], &[0], |_| f64::INFINITY), None);
    assert_eq!(exactly(&[], &[], |_| 1.0), Some(0.0));
}

/// Feeds over one stretch of the run that overflow as they cancel, seven
/// of 1e308 A, one of 1.5 pA and seven of -1e308 A (the review's case):
/// their exact sum is the 1.5 pA's, in integers where `fsum`'s partials
/// overflow, and the run carries it.
#[test]
fn feeds_that_overflow_before_they_cancel() {
    let (mut cell, _) = run(true);
    let mut amperes = Vec::new();
    for (k, value) in (0..15).zip(
        std::iter::repeat_n(1e308, 7)
            .chain([1.5e-12])
            .chain(std::iter::repeat_n(-1e308, 7)),
    ) {
        let key = 100 + k;
        cell.faces.push(em_network::Face {
            key,
            plate: 6,
            layer: POLY.into(),
            rect: rect(600, -90, 680, 90),
        });
        amperes.push((key, value));
    }
    let (runs, problems) = measured(&cell, &[], &[at("on", &amperes)]).expect("measured");
    assert!(problems.is_empty(), "{problems:?}");
    assert!(!runs.is_empty());
    let values: Vec<f64> = amperes.iter().map(|(_, v)| *v).collect();
    let regions: Vec<i64> = (0..15).collect();
    let found = exactly(&[0.5; 15], &regions, |r| values[r as usize]);
    assert_eq!(found, Some(0.5 * 1.5e-12));
}

// What poly_test.py's PolyTest held poly.py's `measure_poly_entering` to,
// of cells of its own, through the extension (proposals/done/layout_in_rust.md,
// step 16j): the crate's own. Its drawn cells' cases are poly_currents.rs's
// tests', and check_tests.rs's of a gate's faces.

/// gf180mcuD's poly per square, as its sign-off file gives it (Magic's
/// tech file), poly_test.py's `POLY`.
const POLY_SHEETS: Sheets = Sheets {
    typical: 7.3,
    high: 15.0,
    low: 1.0,
};

/// The typical corner and the nominal supply at 125 °C, as a condition's
/// description names them (testing.py's `TT`).
const TT: &str = "tt, 125 °C, vdd 3.3 V";

/// A milliampere, in amperes.
const MA: f64 = 1e-3;

/// A cell drawn shape by shape, as poly_test.py's helpers draw one, each
/// shape's index its region.
#[derive(Default)]
struct Drawing {
    shapes: Vec<(&'static str, Rect, &'static str)>,
    pins: Vec<Rect>,
}

impl Drawing {
    /// A shape of `net` on `layer`, by its index.
    fn add(&mut self, layer: &'static str, at: Rect, net: &'static str) -> i64 {
        self.shapes.push((layer, at, net));
        (self.shapes.len() - 1) as i64
    }

    /// testing.py's `diffusion`: diffusion of net a over `at`, in its
    /// implant, with one contact at its middle, by its region.
    fn diffusion(&mut self, at: Rect) -> i64 {
        let region = self.add("diff", at, "a");
        self.add(
            "nplus",
            rect(at.x0 - 200, at.y0 - 200, at.x1 + 200, at.y1 + 200),
            "",
        );
        let (cx, cy) = ((at.x0 + at.x1) / 2, (at.y0 + at.y1) / 2);
        self.add("contact", rect(cx - 110, cy - 110, cx + 110, cy + 110), "a");
        region
    }

    /// poly_test.py's `_jumper`: a run of poly of net a from `x0` to `x1`,
    /// `width` wide, at y 0, with a contact and an m1 pad over each end.
    fn jumper(&mut self, x0: i64, x1: i64, width: i64) {
        self.add("poly", rect(x0, 0, x1, width), "a");
        for x in [x0, x1 - 400] {
            let pad = rect(x, 0, x + 400, width.max(400));
            let (cx, cy) = ((pad.x0 + pad.x1) / 2, (pad.y0 + pad.y1) / 2);
            self.add("poly", pad, "a");
            self.add("contact", rect(cx - 110, cy - 110, cx + 110, cy + 110), "a");
            self.add("m1", pad, "a");
        }
    }

    /// testing.py's `split`: net a's diffusion, 20 um long and 0.4 um wide
    /// at y 2 um, with a contact at each end, each under a piece of m1 of
    /// its own: the left one, from y 0 to the diffusion's top, which no pin
    /// leads out of, and the right one, over its contact alone, with a pin.
    /// Its region.
    fn split(&mut self) -> i64 {
        let at = rect(0, 2000, 20000, 2400);
        let region = self.add("diff", at, "a");
        self.add("nplus", rect(-200, 1800, 20200, 2600), "");
        for x in [200, 19800] {
            self.add("contact", rect(x - 110, 2090, x + 110, 2310), "a");
        }
        self.add("m1", rect(0, 0, 400, 2400), "a");
        self.add("m1", rect(19600, 2000, 20000, 2400), "a");
        self.pins.push(rect(19600, 2000, 20000, 2400));
        region
    }

    fn cell(&self) -> Cell {
        Cell {
            shapes: (self.shapes.iter())
                .map(|(layer, r, net)| Shape {
                    layer: (*layer).into(),
                    rect: *r,
                    net: (*net).into(),
                })
                .collect(),
            pins: (self.pins.iter())
                .map(|r| Pin {
                    net: "a".into(),
                    layer: "m1".into(),
                    rect: *r,
                })
                .collect(),
            faces: Vec::new(),
        }
    }
}

/// What enters `amperes`' regions at the DC state `state` at the typical
/// condition, each its size the same, and what the floor left out of each
/// of `left_out`'s.
fn at_tt(state: &str, amperes: &[(i64, f64)], left_out: &[(i64, f64)]) -> Entering {
    Entering {
        condition: TT.to_string(),
        left_out: left_out.iter().map(|(r, q)| (*r, vec![*q])).collect(),
        ..at(state, amperes)
    }
}

/// `cell` measured on gf180mcuD at `states`, poly at gf180mcuD's sheets.
fn measured_on_gf180(cell: &Cell, states: &[Entering]) -> (Vec<Run>, Vec<Problem>) {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let rules = rules_of(&tech, cell);
    measure_poly_entering(
        cell,
        &[],
        &rules,
        &tech,
        states,
        POLY_SHEETS,
        MeshSize::UNIT,
        3.0,
    )
    .expect("measured")
}

/// The first of `runs` of the most of `key`, as Python's `max` finds it.
fn first_most(runs: &[Run], key: impl Fn(&Run) -> f64) -> &Run {
    (runs.iter())
        .reduce(|most, run| if key(run) > key(most) { run } else { most })
        .expect("a run")
}

/// Two states 4e-7 apart, tied: the run names the first, and gives the
/// later's larger current per um and drop as judged, which its verdicts
/// read; a run straddling the floor is reported as above it, its states
/// named and judged as at 1 mA (poly_test.py's
/// `test_tied_states_name_a_run_and_its_judged_figures_hold_it`, beside
/// `tied_states_name_a_run_and_its_judged_figures_hold_it`).
#[test]
fn tied_states_above_the_floor_and_straddling_it() {
    let mut drawing = Drawing::default();
    drawing.jumper(0, 10000, 180);
    let near = drawing.diffusion(rect(-2000, 0, -1000, 1000));
    let far = drawing.diffusion(rect(11000, 0, 12000, 1000));
    drawing.add("m1", rect(-2000, 0, 400, 1000), "a");
    drawing.add("m1", rect(9600, 0, 12000, 1000), "a");
    drawing.pins.push(rect(11000, 0, 12000, 1000));
    let cell = drawing.cell();
    for amperes in [MA, 1e-12] {
        let states: Vec<Entering> = [("before", 1.0 - 2e-7), ("after", 1.0 + 2e-7)]
            .iter()
            .map(|(name, scale)| at_tt(name, &[(near, amperes * scale), (far, 3e-12)], &[]))
            .collect();
        let (runs, problems) = measured_on_gf180(&cell, &states);
        assert!(problems.is_empty(), "{amperes}: {problems:?}");
        let narrow: Vec<&Run> = runs.iter().filter(|r| r.narrowest_um < 0.2).collect();
        let [run] = &narrow[..] else {
            panic!("{amperes}: {} narrow runs, not one", narrow.len());
        };
        assert_eq!(states[run.at].state, "before", "{amperes}");
        let (judged_ma, judged_drop) = run.judged();
        assert!(judged_ma > run.ma_per_um, "{amperes}: {judged_ma}");
        if amperes == MA {
            let drop_at = run.drop_at.expect("the drop's state");
            assert_eq!(states[drop_at].state, "before");
            assert!(judged_drop > run.drop_mv, "{judged_drop}");
        }
    }
}

/// A run of poly 0.18 um wide, gf180mcuD's least, the one link from a piece
/// of net a's metal without a pin, where 1 mA enters at a diffusion
/// contact, to one with a pin, carries it all, 5.6 mA per um; at the high
/// resistances, 1 mA over 53 squares at 15 ohms drops about 0.8 V
/// (`test_poly_that_joins_two_pieces_of_metal`; without the poly meshed,
/// measuring_tests.rs's `metal_that_poly_alone_joins_has_no_way_out`).
#[test]
fn poly_that_joins_two_pieces_of_metal() {
    let mut drawing = Drawing::default();
    drawing.jumper(0, 10000, 180);
    let region = drawing.diffusion(rect(-2000, 0, -1000, 1000));
    drawing.add("m1", rect(-2000, 0, 400, 1000), "a");
    drawing.add("m1", rect(9600, 0, 12000, 1000), "a");
    drawing.pins.push(rect(11000, 0, 12000, 1000));
    let (runs, problems) =
        measured_on_gf180(&drawing.cell(), &[at_tt("midway", &[(region, MA)], &[])]);
    assert!(problems.is_empty(), "{problems:?}");
    let narrow: Vec<&Run> = runs.iter().filter(|r| r.narrowest_um < 0.2).collect();
    assert!(!narrow.is_empty());
    for run in narrow {
        assert!(
            (run.narrowest_um - 0.18).abs() < 5e-8,
            "{}",
            run.narrowest_um
        );
        assert!((run.ma() - 1.0).abs() < 5e-7, "{}", run.ma());
        assert!(
            (run.ma_per_um - 1.0 / 0.18).abs() < 5e-5,
            "{}",
            run.ma_per_um
        );
        assert_eq!(run.drop_resistances, "high");
        assert!(run.drop_mv > 500.0, "{}", run.drop_mv);
    }
}

/// What the floor left out is tolerated on a piece of metal and poly that
/// no pin leads out of by the piece's share of each region: the left piece
/// of `split`, with a run of poly from its m1 to a pad of its own, takes
/// half of the diffusion's 2.2 pA and 2.6 pA, 1.1 pA and 1.3 pA, beside half
/// of the 0.8 pA and 0.4 pA left out of it, 0.4 pA and 0.2 pA, so that 1.1
/// pA could be 0.7 pA with every current and balances, and 1.3 pA couldn't
/// be under 1.1 pA and fails
/// (`test_what_the_floor_leaves_out_of_a_piece_without_a_pin`).
#[test]
fn what_the_floor_leaves_out_of_a_piece_without_a_pin() {
    let mut drawing = Drawing::default();
    let region = drawing.split();
    drawing.jumper(0, 10000, 180);
    let states = [
        at_tt("early", &[(region, 2.2e-12)], &[(region, 8e-13)]),
        at_tt("late", &[(region, 2.6e-12)], &[(region, 4e-13)]),
    ];
    let (_, problems) = measured_on_gf180(&drawing.cell(), &states);
    let words: Vec<String> = problems.iter().map(|p| p.words(&states)).collect();
    assert_eq!(
        words,
        [format!(
            "late at {TT}: 1.3e-06 uA enters a piece of a's metal and poly that no pin leads out of"
        )]
    );
}

/// Poly beside an m1 wire of the same net, each 0.4 um wide, joined at both
/// ends by one contact, 9.6 um apart, carries a share of the wire's 1 mA by
/// their resistances, the most at the low ones, where poly's falls the
/// furthest: 24 squares of m1 at 0.076 ohms against 24 of poly at 1.0 and
/// two contacts on poly at 5.9, 1.824 / 37.624 of it, 0.0485 mA, by hand.
/// Its drop is the wire's less the contacts', the most at the high
/// resistances: 2.496 ohms of m1 carry nearly the whole 1 mA, 2.496 mV, of
/// which the poly's 360 ohms against its contacts' 30 take 2.30 mV
/// (`test_poly_beside_metal_shares_its_current`).
#[test]
fn poly_beside_metal_shares_its_current() {
    let mut drawing = Drawing::default();
    drawing.jumper(0, 10000, 400);
    let region = drawing.diffusion(rect(-2000, 0, -1000, 1000));
    drawing.add("m1", rect(-2000, 0, -1000, 1000), "a");
    drawing.add("m1", rect(-2000, 0, 12000, 400), "a");
    drawing.pins.push(rect(11000, 0, 12000, 400));
    let (runs, problems) =
        measured_on_gf180(&drawing.cell(), &[at_tt("midway", &[(region, MA)], &[])]);
    assert!(problems.is_empty(), "{problems:?}");
    let worst = first_most(&runs, Run::ma);
    assert_eq!(worst.resistances, "low");
    let share = 1.824 / (1.824 + 24.0 + 2.0 * 5.9);
    assert!((worst.ma() - share).abs() <= 0.1 * share, "{}", worst.ma());
    let dropped = first_most(&runs, |r| r.drop_mv);
    assert_eq!(dropped.drop_resistances, "high");
    assert!(
        (dropped.drop_mv - 2.30).abs() <= 0.15 * 2.30,
        "{}",
        dropped.drop_mv
    );
}

/// A diagonal-only poly run measures its DC voltage drop
/// across fixed physical box-boundary ends rather than immediately adjacent
/// staircase cells, so the reported drop converges on mesh refinement instead
/// of halving with each halving, keeping the `narrow_poly` verdict consistent.
#[test]
fn diagonal_poly_run_drop_and_verdict_stay_consistent_on_refinement() {
    let mut drawing = Drawing::default();
    // Two wide 1.5 um poly arms meeting in a 250 x 250 nm corner overlap
    // (diagonal width = hypot(0.25, 0.25) = 0.3536 um < 1.5 um): a lone
    // diagonal section forms its own poly run.
    drawing.add("poly", rect(0, 0, 5000, 1500), "a");
    drawing.add("poly", rect(4750, 1250, 6250, 6250), "a");
    // Feed 1 mA into the left arm through a contact on m1 from diffusion.
    let region = drawing.diffusion(rect(-1500, 250, -500, 1250));
    drawing.add("m1", rect(-1500, 250, 1000, 1250), "a");
    drawing.add("contact", rect(200, 400, 800, 1100), "a");
    // Exit at the far end of the vertical arm through a contact to an m1 pin.
    drawing.add("contact", rect(5150, 5400, 5850, 6000), "a");
    drawing.add("m1", rect(4750, 5200, 6250, 6250), "a");
    drawing.pins.push(rect(4750, 5200, 6250, 6250));
    let cell = drawing.cell();

    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let rules = rules_of(&tech, &cell);
    let sheets = Sheets {
        typical: 1.0,
        high: 1.0,
        low: 1.0,
    };
    let expected_w = 0.25_f64.hypot(0.25);

    let mut drops = Vec::new();
    for size in [
        MeshSize::UNIT,
        MeshSize::inv_pow2(1),
        MeshSize::inv_pow2(2),
        MeshSize::inv_pow2(3),
    ] {
        let (runs, problems) = measure_poly_entering(
            &cell,
            &[],
            &rules,
            &tech,
            &[at_tt("on", &[(region, MA)], &[])],
            sheets,
            size,
            3.0,
        )
        .expect("measured");
        assert!(problems.is_empty(), "size {size:?}: {problems:?}");
        let diag = runs
            .iter()
            .find(|r| (r.narrowest_um - expected_w).abs() < 1e-6)
            .unwrap_or_else(|| panic!("size {size:?}: no diagonal run in {runs:?}"));
        assert!((diag.ma() - 1.0).abs() < 1e-4, "size {size:?}: {diag:?}");
        drops.push(diag.drop_mv);
    }
    // Physical box-boundary drop converges (~0.38 mV at 1 ohm/sq, 1 mA)
    // instead of halving from 0.514 -> 0.258 -> 0.128 mV as mesh size halves.
    assert!(
        drops.iter().all(|&d| (0.35..=0.55).contains(&d)),
        "{drops:?}"
    );
    let r1 = (drops[1] - drops[0]).abs() / drops[1];
    let r2 = (drops[2] - drops[1]).abs() / drops[2];
    let r3 = (drops[3] - drops[2]).abs() / drops[3];
    assert!(
        r1 < 0.08 && r2 < 0.09 && r3 < 0.04,
        "drops did not converge: {drops:?}"
    );
    // Verdict against a 1 mV drop threshold stays identical across all three
    // mesh refinements (below 1 mV at 1 ohm/sq, above 1 mV at 3 ohm/sq).
    assert!(drops.iter().all(|&d| d < 1.0), "{drops:?}");
    let high_sheets = Sheets {
        typical: 3.0,
        high: 3.0,
        low: 3.0,
    };
    for size in [MeshSize::UNIT, MeshSize::inv_pow2(1), MeshSize::inv_pow2(2)] {
        let (runs, problems) = measure_poly_entering(
            &cell,
            &[],
            &rules,
            &tech,
            &[at_tt("on", &[(region, MA)], &[])],
            high_sheets,
            size,
            3.0,
        )
        .expect("measured");
        assert!(problems.is_empty(), "size {size:?}: {problems:?}");
        let diag = runs
            .iter()
            .find(|r| (r.narrowest_um - expected_w).abs() < 1e-6)
            .expect("diagonal run");
        assert!(diag.drop_mv > 1.0, "size {size:?}: {}", diag.drop_mv);
    }
}

/// `measure_poly_entering` must not apply
/// current-density KCL diagonal pruning to `poly`, because a pruned diagonal
/// still contributes boundary potential samples to its grouped run's voltage
/// drop in `narrow_poly`.
#[test]
fn poly_voltage_drop_keeps_all_visible_diagonals_without_density_pruning() {
    let build_cell = |extra_zero_face: bool| -> Cell {
        let mut faces = vec![
            em_network::Face {
                key: 1,
                plate: 2,
                layer: "poly".into(),
                rect: rect(495, 245, 505, 255),
            },
            em_network::Face {
                key: 2,
                plate: 0,
                layer: "poly".into(),
                rect: rect(489, 132, 499, 142),
            },
        ];
        if extra_zero_face {
            faces.push(em_network::Face {
                key: 3,
                plate: 1,
                layer: "poly".into(),
                rect: rect(150, 350, 500, 700),
            });
        }
        Cell {
            shapes: vec![
                em_network::Shape {
                    layer: "poly".into(),
                    rect: rect(400, 100, 1100, 300),
                    net: "a".into(),
                },
                em_network::Shape {
                    layer: "poly".into(),
                    rect: rect(100, 350, 500, 700),
                    net: "a".into(),
                },
                em_network::Shape {
                    layer: "poly".into(),
                    rect: rect(150, 150, 700, 600),
                    net: "a".into(),
                },
            ],
            pins: Vec::new(),
            faces,
        }
    };

    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let sheets = Sheets {
        typical: 5.2,
        high: 5.2,
        low: 5.2,
    };
    let state = at_tt("on", &[(1, MA), (2, -MA)], &[]);
    let expected_w = 0.3_f64.hypot(0.15);

    let run_once = |extra_zero_face: bool| -> f64 {
        let cell = build_cell(extra_zero_face);
        let rules = rules_of(&tech, &cell);
        let (runs, problems) = measure_poly_entering(
            &cell,
            &[],
            &rules,
            &tech,
            std::slice::from_ref(&state),
            sheets,
            MeshSize::inv_pow2(2),
            3.0,
        )
        .expect("measured");
        assert!(problems.is_empty(), "{problems:?}");
        runs.iter()
            .find(|r| (r.narrowest_um - expected_w).abs() < 1e-6)
            .unwrap_or_else(|| panic!("missing {expected_w} um diagonal run in {runs:?}"))
            .drop_mv
    };

    let bare_drop = run_once(false);
    let ctrl_drop = run_once(true);
    assert!(
        bare_drop > 1.0,
        "expected > 1.0 mV drop with diagonal (150,350)-(500,600) retained, got {bare_drop}"
    );
    assert!(
        (bare_drop - ctrl_drop).abs() < 0.01 * bare_drop,
        "bare ({bare_drop}) and zero-current-face control ({ctrl_drop}) must agree closely"
    );
}

/// An unmeasurable metal diagonal on the same net
/// (e.g. an `m1` pin whose opposite-side exits share a mesh node across an `m1`
/// diagonal) must not block `measure_poly_entering`, because both poly checks
/// only read poly cross-sections while using metal solely for the resistor graph.
#[test]
fn unmeasurable_metal_diagonal_does_not_block_poly_checks() {
    let build_cell = |pin_rect: Rect| -> Cell {
        Cell {
            shapes: vec![
                em_network::Shape {
                    layer: "m1".into(),
                    rect: rect(0, 0, 1800, 230),
                    net: "a".into(),
                },
                em_network::Shape {
                    layer: "m1".into(),
                    rect: rect(1600, 90, 3400, 320),
                    net: "a".into(),
                },
                em_network::Shape {
                    layer: "m1".into(),
                    rect: rect(100, -85, 500, 315),
                    net: "a".into(),
                },
                em_network::Shape {
                    layer: "contact".into(),
                    rect: rect(190, 5, 410, 225),
                    net: "a".into(),
                },
                em_network::Shape {
                    layer: "poly".into(),
                    rect: rect(100, -1100, 500, 315),
                    net: "a".into(),
                },
            ],
            pins: vec![em_network::Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: pin_rect,
            }],
            faces: vec![
                em_network::Face {
                    key: 1,
                    plate: 4,
                    layer: "poly".into(),
                    rect: rect(200, -1000, 400, -950),
                },
                em_network::Face {
                    key: 2,
                    plate: 4,
                    layer: "poly".into(),
                    rect: rect(200, 100, 400, 150),
                },
            ],
        }
    };

    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let sheets = Sheets {
        typical: 5.1,
        high: 5.1,
        low: 5.1,
    };
    let state = at_tt("on", &[(1, MA), (2, -MA)], &[]);

    let run_once = |pin_rect: Rect| -> f64 {
        let cell = build_cell(pin_rect);
        let rules = rules_of(&tech, &cell);
        let (runs, problems) = measure_poly_entering(
            &cell,
            &[],
            &rules,
            &tech,
            std::slice::from_ref(&state),
            sheets,
            MeshSize::UNIT,
            3.0,
        )
        .expect("poly check must not fail on an unmeasurable m1 diagonal");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(runs.len(), 1, "{runs:?}");
        runs[0].drop_mv
    };

    let straddling_drop = run_once(rect(1610, 130, 1790, 190));
    let shifted_drop = run_once(rect(2500, 130, 2680, 190));
    assert!(
        (straddling_drop - 13.055).abs() < 0.05,
        "expected ~13.055 mV length-weighted poly drop, got {straddling_drop}"
    );
    assert!(
        (straddling_drop - shifted_drop).abs() < 1e-9,
        "straddling ({straddling_drop}) and shifted ({shifted_drop}) drops must match"
    );
}

/// Streaming `measure_poly_entering`: two poly nets whose combined cells exceed
/// a per-net cap pass under streaming while failing under collecting budgets;
/// exceeding `total_cells` fails with top-3 `(net, layer)` contributors; and
/// `!held.is_empty()` shape-index bounds checks trigger cleanly across nets.
#[test]
fn measure_poly_entering_streams_nets_and_checks_budgets_and_held() {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let two_cell = Cell {
        shapes: vec![
            Shape {
                layer: "poly".into(),
                rect: rect(0, 0, 5000, 180),
                net: "a".into(),
            },
            Shape {
                layer: "poly".into(),
                rect: rect(0, 2000, 5000, 2180),
                net: "b".into(),
            },
        ],
        pins: vec![
            Pin {
                net: "a".into(),
                layer: "poly".into(),
                rect: rect(4820, 0, 5000, 180),
            },
            Pin {
                net: "b".into(),
                layer: "poly".into(),
                rect: rect(4820, 2000, 5000, 2180),
            },
        ],
        faces: vec![
            Face {
                key: 1,
                plate: 0,
                layer: "poly".into(),
                rect: rect(0, 0, 180, 180),
            },
            Face {
                key: 2,
                plate: 1,
                layer: "poly".into(),
                rect: rect(0, 2000, 180, 2180),
            },
        ],
    };
    let rules = rules_of(&tech, &two_cell);
    let built =
        em_network::networks(&two_cell, &rules, MeshSize::UNIT, 3.0, None).expect("networks");
    assert_eq!(built.len(), 2);
    assert_eq!(built[0].nodes, built[1].nodes);
    let states = [at("on", &[(1, 1e-3), (2, 2e-3)])];

    let baseline = measure_poly_entering(
        &two_cell,
        &[],
        &rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
    )
    .expect("baseline measure_poly_entering");
    assert_eq!(baseline.0.len(), 2);
    assert!(baseline.1.is_empty());

    // Find the exact per-net meshed cell count (may exceed post-pin-merge `nodes`).
    let mut cells_a = built[0].nodes;
    let only_a = HashSet::from(["a".to_string()]);
    while each_network_with_budgets(
        &two_cell,
        &rules,
        MeshSize::UNIT,
        3.0,
        Some(&only_a),
        LayerSections::None,
        None,
        NetworkBudgets {
            net_cells: cells_a,
            total_cells: cells_a,
            ..NetworkBudgets::streaming()
        },
        |_| Ok::<(), ()>(()),
    )
    .is_err()
    {
        cells_a += 1;
    }
    let cells_b = cells_a;

    // Streaming with net_cells = cells_a and total_cells = cells_a + cells_b passes!
    let streaming_budgets = NetworkBudgets {
        net_cells: cells_a,
        total_cells: cells_a + cells_b,
        ..NetworkBudgets::streaming()
    };
    let streamed = measure_poly_entering_with_budgets(
        &two_cell,
        &[],
        None,
        &rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
        streaming_budgets,
    )
    .expect("streaming measure_poly_entering must pass");
    assert_eq!(streamed, baseline);

    // Collecting with the same cap fails on net b.
    let collecting_budgets = NetworkBudgets {
        net_cells: cells_a,
        total_cells: cells_a,
        ..NetworkBudgets::collecting()
    };
    let collect_err = measure_poly_entering_with_budgets(
        &two_cell,
        &[],
        None,
        &rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
        collecting_budgets,
    );
    assert!(
        matches!(
            &collect_err,
            Err(Refused::Raised(Raised::Memory(msg)))
                if msg.contains("net b, layer poly") && msg.contains("(a, poly):")
        ),
        "{collect_err:?}"
    );

    // Streaming exceeding `total_cells` fails with top-3 contributors.
    let total_fail_budgets = NetworkBudgets {
        net_cells: cells_a,
        total_cells: cells_a + cells_b - 1,
        ..NetworkBudgets::streaming()
    };
    let total_err = measure_poly_entering_with_budgets(
        &two_cell,
        &[],
        None,
        &rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
        total_fail_budgets,
    );
    assert!(
        matches!(
            &total_err,
            Err(Refused::Raised(Raised::Memory(msg)))
                if msg.contains("net b, layer poly")
                    && msg.contains("cumulative cell-wide mesh limit")
                    && msg.contains("top (net, layer) contributors:")
                    && msg.contains("(a, poly):")
        ),
        "{total_err:?}"
    );

    // `!held.is_empty()` shape-index bounds check fires on net b's shape index (1).
    let short_held = [("X1".to_string(), "a".to_string())];
    let held_err = measure_poly_entering(
        &two_cell,
        &short_held,
        &rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
    );
    assert!(
        matches!(
            &held_err,
            Err(Refused::Raised(Raised::Index(words))) if words == "list index out of range"
        ),
        "{held_err:?}"
    );
}

/// `DropsBatch` matches unchunked `Drops::add` bit-for-bit on `[1.0, NaN]`,
/// `[NaN, 1.0]`, and multi-chunk (`B = 1`, `B = 2`) spreads (both `most`/`by`
/// and `names`/`namings`).
#[test]
fn drops_batch_matches_unchunked_on_nan_and_multi_chunk() {
    let mk_drops = |n: usize| Drops {
        most: vec![-1.0; n],
        by: vec![None; n],
        names: Names::new(n).expect("names"),
        namings: Vec::new(),
    };
    let of = |c: usize| (c, "typical", format!("exit-{c}"));

    // 1. `[1.0, NaN]` and `[NaN, 1.0]` split across chunk width 1:
    //    `DropsBatch` must NOT commit `1.0` when a later chunk has `NaN`!
    for (label, cols) in [
        ("finite_then_nan", vec![1.0, f64::NAN]),
        ("nan_then_finite", vec![f64::NAN, 1.0]),
        ("finite_tie_and_max", vec![1.0, 2.0, 2.0, 0.5, 3.0]),
        ("all_negative", vec![-3.0, -2.0]),
    ] {
        let mut batched = mk_drops(1);
        let mut batch = DropsBatch::new(1);
        for &v in &cols {
            batch
                .push(&mut batched, &[0], &[v], 1, &of)
                .expect("push chunk");
        }
        batch.finish(&mut batched, &[0], &of);

        // Reference unchunked logic matching `Drops::add`.
        let mut unchunked = mk_drops(1);
        if let Some(c) = argmax(&cols)
            && cols[c] > unchunked.most[0]
        {
            unchunked.most[0] = cols[c];
            unchunked.by[0] = Some(of(c));
        }
        let zeros = vec![0.0; cols.len()];
        unchunked
            .names
            .add(
                &[0],
                matrix(&cols, 1, cols.len()),
                matrix(&cols, 1, cols.len()),
                matrix(&zeros, 1, cols.len()),
                0,
            )
            .expect("names.add");
        unchunked.namings.extend((0..cols.len()).map(&of));

        assert_eq!(
            batched.most[0].to_bits(),
            unchunked.most[0].to_bits(),
            "{label}"
        );
        assert_eq!(batched.by, unchunked.by, "{label}");
        assert_eq!(batched.namings, unchunked.namings, "{label}");
        let z_b = batched.names.zero();
        let z_u = unchunked.names.zero();
        assert_eq!(z_b.to_bits(), z_u.to_bits(), "{label}");
        assert_eq!(
            batched.names.named(0, z_b, false),
            unchunked.names.named(0, z_u, false),
            "{label}"
        );
    }

    // 2. Direct parity between `DropsBatch` (chunk widths 1 and 2) and unchunked
    //    `Drops::add` on a real solved poly network via `Sides`.
    let (cell, region) = run(true);
    let tech = Tech::new(gf180()).expect("gf180");
    let rules = rules_of(&tech, &cell);
    let nets = em_network::networks(&cell, &rules, MeshSize::UNIT, 3.0, None).expect("networks");
    let network = &nets[0];
    let ks: Vec<usize> = (0..network.sections.len())
        .filter(|&k| network.sections[k].layer == POLY)
        .collect();
    let drawn = Drawn::of(network, &cell, &[]);
    let groups = wires(network, &ks, &drawn).expect("wires");
    let (low, high) = averaging(network, &ks).expect("averaging");
    let row_of: HashMap<usize, usize> = ks.iter().enumerate().map(|(r, &k)| (k, r)).collect();
    let rows: Vec<Vec<usize>> = groups
        .iter()
        .map(|g| g.iter().map(|k| row_of[k]).collect())
        .collect();
    let inside: Vec<usize> = (0..groups.len()).collect();
    let run_rows = rows_inside(&rows, &inside);
    let comp = measuring::components(network)
        .into_iter()
        .next()
        .expect("comp");
    let mut member = vec![false; network.nodes];
    for &n in &comp {
        member[n] = true;
    }
    let exit = measuring::exits(network, &member).expect("exits")[0].clone();
    let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
    let g = measuring::conductances(network, &tech, Resistances::Typical, Some(SHEETS.typical))
        .expect("g");
    let solved = Solved::of(network, &comp, &member, &grounded, &g).expect("solved");
    let feeds = Feeds::of(network);
    let currents = [1e-3, 1.5e-3, 0.5e-3, 2e-3, 2.5e-3];
    let entering = product(&feeds, &(0..currents.len()).collect::<Vec<_>>(), |i, r| {
        if r == region { currents[i] } else { 0.0 }
    });
    let found = solved
        .potentials(&feeds.nodes, &entering)
        .expect("potentials");
    let sides = Sides {
        solved: &solved,
        found: &found,
        low: &low,
        high: &high,
    };
    let mut ref_drops = mk_drops(groups.len());
    ref_drops
        .add(&sides, &run_rows, &inside, &of)
        .expect("unchunked Drops::add");

    let dedup = solved.deduplicate_columns(&feeds.nodes, currents.len(), |n, c| entering[n][c]);
    for chunk_w in [1usize, 2] {
        let mut got = mk_drops(groups.len());
        let mut batch = DropsBatch::new(inside.len());
        solved
            .solve_chunks_columns(
                &dedup,
                |n, c| entering[n][c],
                0,
                Some(chunk_w),
                |k_range, pot_chunk| -> Result<(), Refused> {
                    let count = k_range.len();
                    let mut spreads = Vec::with_capacity(inside.len() * count);
                    let mut each = Vec::new();
                    for run in &run_rows {
                        for local in 0..count {
                            each.clear();
                            for &r in *run {
                                each.push(low[r].iter().fold(0.0, |s, &(n, v)| {
                                    s + v * solved.potential_in_chunk(pot_chunk, n, local)
                                }));
                            }
                            for &r in *run {
                                each.push(high[r].iter().fold(0.0, |s, &(n, v)| {
                                    s + v * solved.potential_in_chunk(pot_chunk, n, local)
                                }));
                            }
                            spreads.push((extreme(&each, true) - extreme(&each, false)) * 1e3);
                        }
                    }
                    batch.push(&mut got, &inside, &spreads, count, &of)?;
                    Ok(())
                },
            )
            .expect("chunked drops");
        batch.finish(&mut got, &inside, &of);
        assert_eq!(got.most, ref_drops.most, "chunk_w={chunk_w}");
        assert_eq!(got.by, ref_drops.by, "chunk_w={chunk_w}");
        assert_eq!(got.namings, ref_drops.namings, "chunk_w={chunk_w}");
        let z_g = got.names.zero();
        let z_r = ref_drops.names.zero();
        assert_eq!(z_g.to_bits(), z_r.to_bits(), "chunk_w={chunk_w}");
        for i in 0..groups.len() {
            assert_eq!(
                got.names.named(i, z_g, false),
                ref_drops.names.named(i, z_r, false),
                "chunk_w={chunk_w} run={i}"
            );
        }
    }
}

/// Chunked `measure_poly_entering_with_options` (forced `B = 1` and `B = 2`
/// across 5 distinct states) matches unchunked bit-for-bit, `-0.0` from
/// `exact_dot` is preserved in sparse RHS deduplication keys, and
/// `exactly_sparse` / `left_out_on` fall back on non-finite omitted regions.
#[test]
fn poly_chunked_parity_neg_zero_dedup_and_non_finite_fallbacks() {
    // 1. Forced B = 1 and B = 2 bit-for-bit parity on 5 distinct states.
    let (cell, region) = run(true);
    let tech = Tech::new(gf180()).expect("gf180");
    let rules = rules_of(&tech, &cell);
    let states: Vec<Entering> = [1.0, 1.2, 0.8, 1.5, 1.0 + 1e-8]
        .iter()
        .enumerate()
        .map(|(i, scale)| at(&format!("s{i}"), &[(region, scale * MA)]))
        .collect();
    let baseline = measure_poly_entering_with_options(
        &cell,
        &[],
        None,
        &rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
        NetworkBudgets::streaming(),
        SolveOptions::default(),
    )
    .expect("baseline");
    for b in [1usize, 2] {
        let got = measure_poly_entering_with_options(
            &cell,
            &[],
            None,
            &rules,
            &tech,
            &states,
            SHEETS,
            MeshSize::UNIT,
            3.0,
            NetworkBudgets::streaming(),
            SolveOptions {
                solve_chunk: Some(b),
                response_tile: None,
            },
        )
        .expect("chunked");
        assert_eq!(got, baseline, "B={b} must match bit-for-bit");
    }

    // 2. `-0.0` from `exact_dot` (tiny negative subnormal product underflowing
    //    to `-0.0`) stays distinct from `+0.0` in sparse RHS deduplication keys.
    let neg_zero = em_network::figures::exact_dot(&[(0.5, -f64::from_bits(1))]);
    assert_eq!(neg_zero.to_bits(), (-0.0f64).to_bits());
    let net_2 = Network {
        net: "a".to_string(),
        nodes: 2,
        a: vec![0],
        b: vec![1],
        ..Default::default()
    };
    let solved = Solved::of(&net_2, &[0, 1], &[true, true], &[1], &[1.0]).expect("solved");
    let dedup = solved.deduplicate_columns(&[0], 3, |_, c| match c {
        0 => 0.0,
        1 => neg_zero,
        _ => 0.0,
    });
    assert_eq!(dedup.kept, [0, 1]);
    assert_eq!(dedup.inverse, [0, 1, 0]);

    // 3. `exactly_sparse` returns `None` on a non-finite value at an omitted
    //    region or a non-finite stored share; `left_out_on` falls back to
    //    `0.0 * non_finite -> NaN` on an omitted region.
    assert_eq!(
        exactly_sparse(&[(0, 1.0)], &[2.0, f64::INFINITY], false),
        None
    );
    assert_eq!(exactly_sparse(&[(0, f64::NAN)], &[2.0, 3.0], true), None);
    assert_eq!(exactly_sparse(&[(0, 0.5)], &[2.0, 3.0], true), Some(1.0));
    let feeds = Feeds::from_dense(
        vec![0, 1],
        vec![10, 11],
        vec![vec![1.0, 0.0], vec![0.0, 1.0]],
    );
    let mut state = at("on", &[]);
    state.left_out = [(10, vec![1e-12]), (11, vec![f64::INFINITY])]
        .into_iter()
        .collect();
    let out = left_out_on(&feeds, &[0, 1], &[0], &[state]);
    assert!(
        out[0][0].is_nan(),
        "0.0 * inf on omitted region must be NaN: {:?}",
        out[0][0]
    );
    assert_eq!(out[1][0], f64::INFINITY);
}

/// Consistent fixed-offset `x_c ± d` poly sampling preserves per-chord voltage
/// drop continuity across mesh halving (`size = 1.0` vs `0.5`) — including
/// chords that transition between coboundary and collinear — and applies the
/// exact first-order zero-flux Neumann stencil when `d = dist_left` places
/// `x_L` on the exterior boundary `∂U`.
#[test]
fn fixed_offset_poly_sampling_continuity_and_neumann_boundary() {
    let tech = Tech::new(gf180()).expect("gf180");

    // 1. Wide poly junction with opposite-side narrow stubs: compare voltage
    // drop at size = 1.0 (where coarse cells trigger coboundary completion)
    // vs size = 0.5 (collinear refinement).
    let mut junc_shapes = vec![
        ("poly", rect(0, 0, 2_400, 2_400)),
        ("poly", rect(800, 2_400, 1_160, 4_000)),
        ("poly", rect(1_240, -1_600, 1_600, 0)),
        ("contact", rect(870, 3_670, 1_090, 3_890)),
        ("m1", rect(800, 3_600, 1_160, 4_000)),
        ("contact", rect(1_310, -1_490, 1_530, -1_270)),
        ("m1", rect(1_240, -1_600, 1_600, -1_200)),
    ];
    let diff_region = junc_shapes.len() as i64;
    junc_shapes.push(("diff", rect(700, 4_400, 1_260, 4_760)));
    junc_shapes.push(("nplus", rect(500, 4_200, 1_460, 4_960)));
    junc_shapes.push(("contact", rect(870, 4_470, 1_090, 4_690)));
    junc_shapes.push(("m1", rect(800, 3_600, 1_160, 4_760)));
    let junc_cell = Cell {
        shapes: junc_shapes
            .iter()
            .map(|(l, r)| Shape {
                layer: (*l).into(),
                rect: *r,
                net: if *l == "nplus" { "" } else { "a" }.into(),
            })
            .collect(),
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(1_240, -1_600, 1_600, -1_200),
        }],
        faces: Vec::new(),
    };
    let junc_rules = rules_of(&tech, &junc_cell);
    let states = [at("on", &[(diff_region, 0.2e-3)])];
    let (runs_10, probs_10) = measure_poly_entering(
        &junc_cell,
        &[],
        &junc_rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
    )
    .expect("size 1.0");
    let (runs_05, probs_05) = measure_poly_entering(
        &junc_cell,
        &[],
        &junc_rules,
        &tech,
        &states,
        SHEETS,
        MeshSize::inv_pow2(1),
        3.0,
    )
    .expect("size 0.5");
    assert!(probs_10.is_empty() && probs_05.is_empty());
    let w10 = worst(&runs_10);
    let w05 = worst(&runs_05);
    assert!(
        (w10.ma_per_um - w05.ma_per_um).abs() <= 0.03 * w05.ma_per_um,
        "poly current density must stay continuous across halving: 1.0={} vs 0.5={}",
        w10.ma_per_um,
        w05.ma_per_um
    );
    assert!(
        (w10.drop_mv - w05.drop_mv).abs() <= 0.05 * w05.drop_mv,
        "poly voltage drop must stay continuous across halving: 1.0={} mV vs 0.5={} mV",
        w10.drop_mv,
        w05.drop_mv
    );

    // 2. One-sided Neumann boundary stencil and exact center-to-center FVM drop:
    // on a short poly bar `[0, 540] x [0, 180]` with contacts at `[0, 180]` and
    // `[360, 540]` (1.5 squares center-to-center across the 90 nm sub-cells ->
    // 12.0 mV at 1 mA, R_high = 8 ohm/sq), plus an extra chord at `x = 60`
    // (`dist_left = 60 < h_poly / 2 = 90` so `d = dist_left` places `x_L = 0`
    // directly on `∂U`): every poly `SectionEnds` has normalized weights summing
    // to 1.0, the boundary-adjacent chord uses the zero-flux Neumann stencil at
    // `x_L = 0` without extrapolating outside `U`, and the run drop matches
    // 12.0 mV exactly.
    let short_poly = Cell {
        shapes: vec![
            Shape {
                layer: "poly".into(),
                rect: rect(0, 0, 540, 180),
                net: "a".into(),
            },
            Shape {
                layer: "contact".into(),
                rect: rect(0, 0, 180, 180),
                net: "a".into(),
            },
            Shape {
                layer: "m1".into(),
                rect: rect(0, 0, 180, 180),
                net: "a".into(),
            },
            Shape {
                layer: "contact".into(),
                rect: rect(360, 0, 540, 180),
                net: "a".into(),
            },
            Shape {
                layer: "m1".into(),
                rect: rect(360, 0, 540, 180),
                net: "a".into(),
            },
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(360, 0, 540, 180),
        }],
        faces: vec![Face {
            key: 42,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 180, 180),
        }],
    };
    let short_rules = rules_of(&tech, &short_poly);
    let nets = em_network::networks(&short_poly, &short_rules, MeshSize::UNIT, 3.0, None)
        .expect("short net");
    let poly_ends: Vec<_> = nets[0]
        .section_ends
        .iter()
        .filter(|se| nets[0].sections[se.section].layer == "poly")
        .collect();
    assert!(
        !poly_ends.is_empty(),
        "expected fixed-offset SectionEnds on poly sections"
    );
    for se in &poly_ends {
        let sum_lo: f64 = se.low.iter().map(|&(_, w)| w).sum();
        let sum_hi: f64 = se.high.iter().map(|&(_, w)| w).sum();
        assert!(
            (sum_lo - 1.0).abs() < 1e-12,
            "low weights must sum to 1: {sum_lo}"
        );
        assert!(
            (sum_hi - 1.0).abs() < 1e-12,
            "high weights must sum to 1: {sum_hi}"
        );
    }
    let (short_runs, short_probs) = measure_poly_entering(
        &short_poly,
        &[],
        &short_rules,
        &tech,
        &[at("on", &[(42, 1e-3)])],
        SHEETS,
        MeshSize::UNIT,
        3.0,
    )
    .expect("short poly measure");
    assert!(short_probs.is_empty(), "{short_probs:?}");
    let sw = worst(&short_runs);
    assert!(
        (sw.drop_mv - 12.0).abs() < 1e-6,
        "short poly drop should match 12.0 mV (1.5 squares at 8 ohm/sq), got {} mV",
        sw.drop_mv
    );

    // Explicit zero-flux Neumann boundary chord (`dist_left = 60 < h_poly / 2 = 90`):
    // a poly bar `[0, 540] x [0, 180]` with a Face at `[0, 60] x [0, 180]` creates
    // a chord at `x = 60` whose `x_L = 0` sits directly on `∂U`.
    let neumann_cell = Cell {
        shapes: vec![Shape {
            layer: "poly".into(),
            rect: rect(0, 0, 540, 180),
            net: "a".into(),
        }],
        pins: vec![Pin {
            net: "a".into(),
            layer: "poly".into(),
            rect: rect(480, 0, 540, 180),
        }],
        faces: vec![Face {
            key: 7,
            plate: 0,
            layer: "poly".into(),
            rect: rect(0, 0, 60, 180),
        }],
    };
    let n_nets = em_network::networks(&neumann_cell, &short_rules, MeshSize::UNIT, 3.0, None)
        .expect("neumann poly net");
    let at_60 = n_nets[0]
        .section_ends
        .iter()
        .find(|se| {
            matches!(
                n_nets[0].sections[se.section].span(),
                Span::Axis {
                    axis: Axis::X,
                    at,
                    ..
                } if (at - 60.0).abs() < 1e-9
            )
        })
        .expect("chord at x = 60 must emit SectionEnds");
    assert!(
        at_60.low.iter().all(|&(_, w)| w > 0.0),
        "Neumann boundary stencil at x_L = 0 must assign strictly positive weights: {:?}",
        at_60.low
    );
    let sum_lo: f64 = at_60.low.iter().map(|&(_, w)| w).sum();
    let sum_hi: f64 = at_60.high.iter().map(|&(_, w)| w).sum();
    assert!((sum_lo - 1.0).abs() < 1e-12);
    assert!((sum_hi - 1.0).abs() < 1e-12);
}

/// Whole-run holder and holder-frame `local_shapes`:
/// 1. A poly run wholly inside a mirrored and rotated child `"X1"` carries
///    `(instance="X1", instance_net="n")` and `local_shapes` equal to the
///    standalone child's sorted poly rectangles.
/// 2. A straight poly run that crosses a child/parent boundary — even though
///    its worst (first tied) cross-section lies wholly inside `"X1"` — gets
///    holder `("", "")` (parent) and top-frame `local_shapes`.
#[test]
fn whole_run_holder_and_mirrored_rotated_local_shapes() {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");

    // 1. Standalone child run vs same run placed via a mirrored+rotated transform.
    let (child_cell, region) = run(true);
    let states = [at("on", &[(region, 1e-3)])];
    let (child_runs, _) = measure_poly_entering(
        &child_cell,
        &[],
        &rules_of(&tech, &child_cell),
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
    )
    .expect("child measured");
    let child_worst = worst(&child_runs);
    assert!(child_worst.instance.is_empty());
    assert!(!child_worst.local_shapes.is_empty());

    let transform = Transform {
        x: 10_000,
        y: -5_000,
        rotation: 90,
        mirror: true,
    };
    let placed_cell = Cell {
        shapes: child_cell
            .shapes
            .iter()
            .map(|s| Shape {
                layer: s.layer.clone(),
                rect: transform.checked_rect(&s.rect).expect("rect"),
                net: s.net.clone(),
            })
            .collect(),
        pins: child_cell
            .pins
            .iter()
            .map(|p| Pin {
                net: p.net.clone(),
                layer: p.layer.clone(),
                rect: transform.checked_rect(&p.rect).expect("pin rect"),
            })
            .collect(),
        faces: Vec::new(),
    };
    let all_held = vec![("X1".to_string(), "n".to_string()); placed_cell.shapes.len()];
    let transforms = HashMap::from([("X1".to_string(), transform)]);
    let (placed_runs, _) = measure_poly_entering_with_transforms(
        &placed_cell,
        &all_held,
        &transforms,
        &rules_of(&tech, &placed_cell),
        &tech,
        &states,
        SHEETS,
        MeshSize::UNIT,
        3.0,
    )
    .expect("placed measured");
    let placed_worst = worst(&placed_runs);
    assert_eq!(
        (
            placed_worst.instance.as_str(),
            placed_worst.instance_net.as_str()
        ),
        ("X1", "n")
    );
    assert_eq!(placed_worst.local_shapes, child_worst.local_shapes);

    // 2. Straight poly run crossing from child "X1" into parent "".
    //    Left pad + left half of bar belong to "X1"; right half + right pad belong to "".
    let mid = LENGTH / 2;
    let shapes: Vec<(&str, Rect, (&str, &str))> = vec![
        // Left pad (child "X1").
        ("poly", rect(-200, -200, 200, 200), ("X1", "n")),
        ("contact", rect(-110, -110, 110, 110), ("X1", "n")),
        ("m1", rect(-200, -200, 200, 200), ("X1", "n")),
        // Right pad (parent "").
        (
            "poly",
            rect(LENGTH - 200, -200, LENGTH + 200, 200),
            ("", ""),
        ),
        (
            "contact",
            rect(LENGTH - 110, -110, LENGTH + 110, 110),
            ("", ""),
        ),
        ("m1", rect(LENGTH - 200, -200, LENGTH + 200, 200), ("", "")),
        // Poly bar split at mid: left half in "X1", right half in "".
        ("poly", rect(0, -WIDTH / 2, mid, WIDTH / 2), ("X1", "n")),
        ("poly", rect(mid, -WIDTH / 2, LENGTH, WIDTH / 2), ("", "")),
        // Feed diffusion & m1 on left (child "X1").
        ("diff", rect(-3145, -145, -2855, 145), ("X1", "n")),
        ("nplus", rect(-3345, -345, -2655, 345), ("X1", "n")),
        ("contact", rect(-3110, -110, -2890, 110), ("X1", "n")),
        ("m1", rect(-3200, -200, 200, 200), ("X1", "n")),
    ];
    let split_region = 8i64;

    let split_cell = Cell {
        shapes: shapes
            .iter()
            .map(|(layer, r, _)| Shape {
                layer: (*layer).into(),
                rect: *r,
                net: if *layer == "nplus" { "" } else { "a" }.into(),
            })
            .collect(),
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(LENGTH - 200, -200, LENGTH + 200, 200),
        }],
        faces: Vec::new(),
    };
    let split_held: Vec<(String, String)> = shapes
        .iter()
        .map(|(_, _, (inst, net))| ((*inst).to_string(), (*net).to_string()))
        .collect();
    let (split_runs, split_problems) = measure_poly_entering_with_transforms(
        &split_cell,
        &split_held,
        &transforms,
        &rules_of(&tech, &split_cell),
        &tech,
        &[at("on", &[(split_region, 1e-3)])],
        SHEETS,
        MeshSize::UNIT,
        3.0,
    )
    .expect("split measured");
    assert!(split_problems.is_empty(), "{split_problems:?}");
    let split_worst = worst(&split_runs);
    // Worst cross-section is at x = 0.2 um (inside "X1"), yet the straight run
    // extends into parent's poly so the whole-run holder must be "".
    assert_eq!((split_worst.x_um, split_worst.y_um), (0.2, 0.0));
    assert_eq!(
        (
            split_worst.instance.as_str(),
            split_worst.instance_net.as_str()
        ),
        ("", "")
    );
    // Top-frame local_shapes contains both halves of the bar.
    assert!(
        split_worst.local_shapes.contains(&ProtoRect {
            x0: 0,
            y0: -WIDTH / 2,
            x1: mid,
            y1: WIDTH / 2,
            ..Default::default()
        }) && split_worst.local_shapes.contains(&ProtoRect {
            x0: mid,
            y0: -WIDTH / 2,
            x1: LENGTH,
            y1: WIDTH / 2,
            ..Default::default()
        }),
        "expected both poly halves in top-frame local_shapes: {:?}",
        split_worst.local_shapes
    );

    // 3. Missing or uninvertible transform clears child holder and keeps
    //    top-frame rectangles rather than pairing a child holder with top coords.
    let top_bar = transform
        .checked_rect(&rect(0, -WIDTH / 2, LENGTH, WIDTH / 2))
        .expect("top bar");
    let expected_top_bar = ProtoRect {
        x0: top_bar.x0,
        y0: top_bar.y0,
        x1: top_bar.x1,
        y1: top_bar.y1,
        ..Default::default()
    };
    let missing = HashMap::new();
    let uninvertible = HashMap::from([(
        "X1".to_string(),
        Transform {
            x: i64::MIN,
            y: 0,
            rotation: 0,
            mirror: false,
        },
    )]);
    for (label, bad_transforms) in [("missing", &missing), ("uninvertible", &uninvertible)] {
        let (bad_runs, _) = measure_poly_entering_with_transforms(
            &placed_cell,
            &all_held,
            bad_transforms,
            &rules_of(&tech, &placed_cell),
            &tech,
            &states,
            SHEETS,
            MeshSize::UNIT,
            3.0,
        )
        .expect(label);
        let bad_worst = worst(&bad_runs);
        assert_eq!(bad_worst.instance, "", "{label}");
        assert_eq!(bad_worst.instance_net, "", "{label}");
        assert!(
            bad_worst.local_shapes.contains(&expected_top_bar),
            "{label}: expected top-frame bar {expected_top_bar:?} in {:?}",
            bad_worst.local_shapes
        );
    }
}
