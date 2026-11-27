use std::collections::HashMap;

use em_network::{Axis, CutRule, Pin, Section, Shape};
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
        1.0,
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
    let section = Section {
        layer: POLY.to_string(),
        axis: Axis::X,
        at: 0.0,
        low: 0.0,
        high: 1.0,
    };
    let network = Network {
        net: "a".to_string(),
        nodes: 5,
        // A cut, then three faces: the first two from one cell.
        a: vec![4, 3, 3, 1],
        b: vec![0, 0, 2, 4],
        sections: vec![section.clone(), section],
        rows: vec![0, 0, 0, 0],
        columns: vec![2, 0, 1, 1],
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
    let feeds = Feeds {
        nodes: vec![0, 1, 2, 3],
        regions: vec![10, 11],
        shares: vec![
            vec![1.0, 0.0],
            vec![0.5, 0.0],
            vec![0.0, 1.0],
            vec![0.0, 0.5],
        ],
    };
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
    let feeds = Feeds {
        nodes: vec![0],
        regions: vec![10, 11, 12],
        shares: vec![vec![0.37, 0.37, 0.37]],
    };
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
