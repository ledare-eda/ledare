// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The network that the crate builds from a cell's shapes, on cells drawn
//! shape by shape on gf180mcuD, as network_test.py held network.py's: its
//! cross-sections, cuts and conductances, its pins' exits, the contacts and
//! plates where current enters it, who holds its shapes, and what it
//! refuses; and a few cells' networks held to the goldens that
//! record_network_goldens.rs recorded of them (network_goldens.rs). A test
//! of the crate's public functions apart from its library's sources, so
//! that it reruns none of the reports that link the crate.

mod network_cells;
mod network_golden_cells;
mod network_goldens;

use std::collections::HashSet;

use em_network::measuring::{Drawn, Holder, Units, conductances};
use em_network::{Amount, Axis, Cell, Cut, Network, Section, Span};
use geometry::Rect;
use network_cells::{MA, Sketch, centered, rect, refused, tech};
use tech::{Resistances, Tech};

/// The ohms of `cut` at `corner`, as `conductances` divides its cut
/// layer's resistance over its cuts.
fn ohms(tech: &Tech, cut: &Cut, corner: Resistances) -> f64 {
    let resistance = tech
        .resistance(&cut.layer, corner, &cut.below, &cut.implant)
        .expect("the cut's resistance");
    resistance / cut.shapes.len() as f64
}

/// Whether `a` and `b` agree to seven places, as unittest's
/// `assertAlmostEqual`.
fn almost(a: f64, b: f64) -> bool {
    ((a - b) * 1e7).round() == 0.0
}

/// Four via1s where a pad meets a strap, an array no longer than they are
/// wide, are one resistor whose cuts share its current; four along a wire
/// narrower than them are each their own (network_test.py's
/// `test_a_compact_array_shares_its_current`; that the array carries all
/// of the 1 mA is measuring_tests.rs' `a_compact_array_carries_its_current`).
#[test]
fn a_compact_array_shares_its_current() {
    let tech = tech();
    let mut sketch = Sketch::default();
    sketch.contacted("a", rect(0, 0, 2000, 2000));
    sketch.add("m1", rect(0, 0, 2000, 2000), "a");
    sketch.add("m2", rect(0, 0, 2000, 20000), "a");
    for x in [500, 1020] {
        for y in [500, 1020] {
            sketch.add("via1", rect(x, y, x + 260, y + 260), "a");
        }
    }
    sketch.pin("a", "m2", rect(0, 18000, 2000, 20000));
    let network = sketch.network(&tech, "a");
    let arrays: Vec<(usize, &Cut)> = (network.cuts.iter().enumerate())
        .filter(|(_, c)| c.layer == "via1")
        .collect();
    let [(k, array)] = arrays[..] else {
        panic!("one array of via1s, not {}", arrays.len());
    };
    assert_eq!(array.shapes.len(), 4);
    let typical = ohms(&tech, array, Resistances::Typical);
    assert!(almost(typical, 4.5 / 4.0), "{typical}");
    let found = conductances(&network, &tech, Resistances::Typical, None).expect("conductances");
    assert_eq!(found[k], 1.0 / typical);
    // `per(MA)`: a current through it in mA per cut, of its size.
    let units = Units::of(&network);
    for amperes in [MA, -MA] {
        let per = units.scaled(&[vec![amperes]], &units.per_cut[k..=k], f64::abs);
        assert!(almost(per[0], 0.25), "{per:?}");
    }

    let mut sketch = Sketch::default();
    sketch.contacted("a", rect(0, 0, 400, 400));
    sketch.add("m1", rect(0, 0, 3000, 400), "a");
    sketch.add("m2", rect(0, 0, 3000, 400), "a");
    for x in (0..2080).step_by(520) {
        sketch.add("via1", rect(x, 70, x + 260, 330), "a");
    }
    sketch.pin("a", "m2", rect(2600, 0, 3000, 400));
    let network = sketch.network(&tech, "a");
    let cuts: Vec<usize> = (network.cuts.iter())
        .filter(|c| c.layer == "via1")
        .map(|c| c.shapes.len())
        .collect();
    assert_eq!(cuts, [1, 1, 1, 1]);
}

/// A finger's row of contacts, each its own: the diffusion joins nothing,
/// each contact a cut of its own, of the diffusion's implant
/// (network_test.py's `test_a_diffusions_contacts_share_its_current`; that
/// each carries a quarter is measuring_tests.rs'
/// `a_diffusion_s_contacts_share_its_current`).
#[test]
fn a_diffusion_s_contacts_are_each_their_own() {
    let tech = tech();
    let mut sketch = Sketch::default();
    sketch.add("diff", rect(0, 0, 500, 4000), "s");
    sketch.add("pplus", rect(-200, -200, 700, 4200), "");
    for y in (200..3800).step_by(900) {
        sketch.add("contact", rect(140, y, 360, y + 220), "s");
    }
    sketch.add("m1", rect(100, 0, 400, 4000), "s");
    sketch.pin("s", "m1", rect(100, 3600, 400, 4000));
    let network = sketch.network(&tech, "s");
    let contacts: Vec<(usize, &Cut)> = (network.cuts.iter().enumerate())
        .filter(|(_, c)| c.layer == "contact")
        .collect();
    assert_eq!(contacts.len(), 4);
    let kinds: HashSet<(usize, &str)> = (contacts.iter())
        .map(|(_, c)| (c.shapes.len(), c.implant.as_str()))
        .collect();
    assert_eq!(kinds, HashSet::from([(1, "pplus")]));
    // The crate's conductance of the first, as the check solves with it.
    let found = conductances(&network, &tech, Resistances::Typical, None).expect("conductances");
    let typical = 1.0 / found[contacts[0].0];
    assert!(almost(typical, 5.2), "{typical}");
}

/// A contact on poly is a cut from poly, of no implant
/// (network_test.py's `test_a_contact_on_poly`).
#[test]
fn a_contact_on_poly() {
    let tech = tech();
    let mut sketch = Sketch::default();
    sketch.add("poly", rect(0, 0, 1000, 1000), "g");
    sketch.add("contact", rect(390, 390, 610, 610), "g");
    sketch.add("m1", rect(0, 0, 5000, 1000), "g");
    sketch.pin("g", "m1", rect(4000, 0, 5000, 1000));
    let network = sketch.network(&tech, "g");
    let [contact] = &network.cuts[..] else {
        panic!("one cut, not {}", network.cuts.len());
    };
    assert_eq!(
        (contact.below.as_str(), contact.implant.as_str()),
        ("poly", "")
    );
    // The crate's conductance of the cut, the first edge, as the check
    // solves with it: of 5.9 ohms.
    let found = conductances(&network, &tech, Resistances::Typical, None).expect("conductances");
    assert_eq!(found[0], 1.0 / 5.9);
}

/// A pin with no metal of its layer and net under it is refused, and so is
/// one over an L whose middle is over none of it: joining every cell under
/// the pin instead would short the L's arms (network_test.py's
/// `test_what_it_refuses`, but a cell that places others, which the crate
/// never reads: the program reads every cell flat).
#[test]
fn what_it_refuses() {
    let tech = tech();
    let mut bare = Sketch::default();
    bare.add("m1", rect(0, 0, 1000, 1000), "a");
    bare.pin("a", "m2", rect(0, 0, 1000, 1000));
    assert_eq!(
        refused(bare.networks(&tech)),
        "the pin m2 (0, 0)-(1, 1) um of a has no m2 of its net under it"
    );

    let mut hollow = Sketch::default();
    hollow.add("m1", rect(0, 0, 4000, 400), "a");
    hollow.add("m1", rect(3600, 0, 4000, 4000), "a");
    hollow.pin("a", "m1", rect(0, 0, 4000, 4000));
    let words = refused(hollow.networks(&tech));
    assert!(
        words.contains(
            "the pin m1 (0, 0)-(4, 4) um of a: its middle, at (2, 2) um, where the check \
             has the current leave it, is over none of its net's m1"
        ),
        "{words}"
    );
}

/// Two 1.5 um wires that overlap 0.3 um by 0.3 um at a corner: the metal
/// narrows to 0.424 um across the overlap's diagonal, which gets its own
/// diagonal cross-section; overlapping 1.2 um by 1.2 um, the diagonal is
/// wider than either wire, and overlapping across one's whole width leaves
/// no opposing concave corners, so neither adds a diagonal cross-section.
#[test]
fn a_narrow_corner_overlap_is_measured() {
    let tech = tech();
    let a = rect(0, 0, 10000, 1500);
    for (b, expected_diagonal) in [
        (
            rect(9700, 1200, 11200, 11200),
            Some(Span::Diagonal {
                x0: 9700,
                y0: 1500,
                x1: 10000,
                y1: 1200,
            }),
        ),
        (rect(8800, 300, 10300, 10300), None),
        (rect(8500, 0, 10000, 10000), None),
        (rect(9700, 1200, 10000, 11200), None),
    ] {
        let sketch = Sketch::wired(&[a, b], &[rect(b.x0, b.y1 - 1000, b.x1, b.y1)]);
        let built = sketch
            .networks(&tech)
            .unwrap_or_else(|e| panic!("{b:?}: {e:?}"));
        let net = built.iter().find(|n| n.net == "a").expect("net a");
        let diagonals: Vec<Span> = (net.sections.iter())
            .filter(|s| s.layer == "m1" && matches!(s.span(), Span::Diagonal { .. }))
            .map(Section::span)
            .collect();
        match expected_diagonal {
            Some(expected) => assert_eq!(diagonals, vec![expected], "{b:?}"),
            None => assert!(diagonals.is_empty(), "{b:?}: {diagonals:?}"),
        }
    }
}

/// A cross-section whose shapes the cell of one instance one level down
/// holds is held by it; one that crosses the cell's own shapes too isn't
/// (`Drawn::holder`); and each cut is of its own via's shape, which the
/// program's naming holds by the instance that holds it
/// (network_test.py's `test_who_holds_a_cross_section_and_a_cut`; the cut's
/// holder is measuring.rs's private `cut_holder`, of these shapes).
#[test]
fn who_holds_a_cross_section_and_a_cut() {
    let tech = tech();
    let mut sketch = Sketch::default();
    sketch.add("m1", rect(0, 0, 10000, 400), "a");
    sketch.add("m1", rect(10000, 0, 20000, 400), "a");
    sketch.add("m2", rect(1000, 0, 2000, 1000), "a");
    let first = sketch.add("via1", centered(1500, 200, 260, 260), "a");
    sketch.add("m2", rect(15000, 0, 16000, 1000), "a");
    let second = sketch.add("via1", centered(15500, 200, 260, 260), "a");
    let mine: Holder = ("X1".to_string(), "q".to_string());
    let its: Holder = Default::default();
    let held = [&mine, &its, &mine, &mine, &its, &its].map(Clone::clone);
    let network = sketch.network(&tech, "a");
    let cell = sketch.cell(&tech, &[]).expect("the cell");
    let drawn = Drawn::of(&network, &cell, &held);
    let by_place: Vec<(f64, Holder)> = (network.sections.iter())
        .filter_map(|s| match s.span() {
            Span::Axis {
                axis: Axis::X, at, ..
            } if s.layer == "m1" => Some((at, drawn.holder(s))),
            _ => None,
        })
        .collect();
    assert!(!by_place.is_empty());
    for (at, holder) in &by_place {
        let expected = if *at < 10000.0 { &mine } else { &its };
        assert_eq!(holder, expected, "at {at}");
    }
    assert!(by_place.iter().any(|(at, h)| *at == 10000.0 && *h == its));
    let mut cuts: Vec<(f64, Vec<usize>)> = (network.cuts.iter())
        .filter(|c| c.layer == "via1")
        .map(|c| (c.x_nm, c.shapes.clone()))
        .collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(cuts, [(1500.0, vec![first]), (15500.0, vec![second])]);
    assert_eq!((&held[first], &held[second]), (&mine, &its));
}

/// A span along a grid line: its length, which its figure's unit divides,
/// and the shapes that it runs over for a stretch, not those that it only
/// touches or misses (network_test.py's `test_a_cross_section`, but its
/// middle, which the crate computes where it names a place, within its
/// report's measuring).
#[test]
fn a_cross_section() {
    let rects = [
        rect(0, 0, 1000, 200),
        rect(500, 100, 600, 300),
        rect(0, 0, 400, 200),
        rect(0, 200, 1000, 400),
    ];
    let mut sketch = Sketch::default();
    for at in rects {
        sketch.add("m1", at, "a");
    }
    let section = |axis, at, low, high| {
        Section::new(
            "m1",
            Span::Axis {
                axis,
                at,
                low,
                high,
            },
        )
    };
    let across = section(Axis::X, 500.0, 0, 200);
    let along = section(Axis::Y, 100.0, 0, 1000);
    let diagonal = Section::new(
        "m1",
        Span::Diagonal {
            x0: 400,
            y0: 200,
            x1: 600,
            y1: 100,
        },
    );
    let network = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), vec![0, 1, 2, 3])],
        sections: vec![across.clone(), along.clone(), diagonal.clone()],
        ..Default::default()
    };
    let cell = Cell {
        shapes: sketch.shapes.clone(),
        ..Default::default()
    };
    let drawn = Drawn::of(&network, &cell, &[]);
    // The figure per um of a span 200 nm long: its current over 0.2 um.
    let units = Units::of(&network);
    assert_eq!(units.per_section[0], 1e6 / 200.0);
    assert!(almost(units.per_section[2], 1e6 / (200.0_f64.hypot(100.0))));
    assert_eq!(drawn.crossed(&across), [rects[0], rects[1]]);
    let crossed = drawn.crossed(&along);
    assert!(crossed.contains(&rects[0]), "{crossed:?}");
    assert!(!crossed.contains(&rects[3]), "{crossed:?}");
    // Diagonal (400, 200)-(600, 100) runs inside rects[0] and rects[1], touches
    // rects[2] and rects[3] only at endpoint (400, 200).
    assert_eq!(drawn.crossed(&diagonal), [rects[0], rects[1]]);
}

/// An array of cuts is a resistor of its cut's resistance over its cuts, a
/// contact's by the conductor and the implant below it, and a current
/// through it is held per cut, either way (network_test.py's
/// `test_a_cut`).
#[test]
fn a_cut() {
    let tech = tech();
    let cut = |layer: &str, cuts: usize, below: &str, implant: &str| Cut {
        layer: layer.to_string(),
        below: below.to_string(),
        implant: implant.to_string(),
        x_nm: 0.0,
        y_nm: 0.0,
        shapes: (0..cuts).collect(),
    };
    let network = Network {
        net: "a".to_string(),
        cuts: vec![cut("via1", 4, "m1", ""), cut("contact", 1, "diff", "pplus")],
        ..Default::default()
    };
    let resistance = |layer, corner, below, implant| {
        tech.resistance(layer, corner, below, implant)
            .expect("the resistance")
    };
    let typical = conductances(&network, &tech, Resistances::Typical, None).expect("typical");
    let high = conductances(&network, &tech, Resistances::High, None).expect("high");
    let via1 = resistance("via1", Resistances::Typical, "m1", "");
    assert!(almost(1.0 / typical[0], via1 / 4.0), "{}", 1.0 / typical[0]);
    // Of more ohms at the high corner than at the typical one: a smaller
    // conductance, and still one above nought.
    assert!(
        typical[0] > high[0] && high[0] > 0.0,
        "{} {}",
        high[0],
        typical[0]
    );
    let contact = resistance("contact", Resistances::Typical, "diff", "pplus");
    assert_eq!(typical[1], 1.0 / contact);
    let units = Units::of(&network);
    for amperes in [MA, -MA] {
        let per = units.scaled(&[vec![amperes]], &units.per_cut[..1], f64::abs);
        assert_eq!(per, [0.25]);
    }
}

/// Each cut's conductance, then each face's: its geometry over its layer's
/// resistance per square, at each set of resistances (network_test.py's
/// `test_the_edges_conductances`).
#[test]
fn the_edges_conductances() {
    let tech = tech();
    let sketch = Sketch::wired(&[rect(0, 0, 400, 400), rect(0, 0, 4000, 400)], &[]);
    let network = sketch.network(&tech, "a");
    for corner in [Resistances::Typical, Resistances::High, Resistances::Low] {
        let found = conductances(&network, &tech, corner, None).expect("conductances");
        let cuts = network.cuts.len();
        assert_eq!(found.len(), cuts + network.face_factor.len());
        for (k, cut) in network.cuts.iter().enumerate() {
            let expected = 1.0 / ohms(&tech, cut, corner);
            assert!(
                (found[k] - expected).abs() <= 1e-7 * expected.abs(),
                "{corner:?}"
            );
        }
        let sheet = tech.resistance("m1", corner, "", "").expect("m1's sheet");
        for (k, factor) in network.face_factor.iter().enumerate() {
            let expected = factor / sheet;
            let at = found[cuts + k];
            assert!((at - expected).abs() <= 1e-7 * expected.abs(), "{corner:?}");
        }
    }
}

/// Two pieces of a net's m1, apart, the second's edges level with the
/// first's middle: the first is meshed on its own edges, as alone, and the
/// second's add no grid line across it (network_test.py's
/// `test_each_piece_is_meshed_on_its_own_edges`).
#[test]
fn each_piece_is_meshed_on_its_own_edges() {
    let tech = tech();
    let wire = rect(0, 0, 10000, 400);
    let other = [rect(0, 2000, 10000, 2400), rect(3010, 2400, 3530, 3000)];
    let sections = |rects: &[Rect]| -> Vec<(bool, f64, f64, f64)> {
        let mut sketch = Sketch::default();
        for at in rects {
            sketch.add("m1", *at, "a");
        }
        let mut found: Vec<(bool, f64, f64, f64)> = (sketch.network(&tech, "a").sections)
            .into_iter()
            .filter_map(|s| {
                let (_, y) = s.middle();
                if !(wire.y0 as f64 <= y && y <= wire.y1 as f64) {
                    return None;
                }
                match s.span() {
                    Span::Axis {
                        axis,
                        at,
                        low,
                        high,
                    } => Some((axis == Axis::X, at, low as f64, high as f64)),
                    Span::Diagonal { .. } => None,
                }
            })
            .collect();
        found.sort_by(|a, b| a.partial_cmp(b).expect("no NaN"));
        found
    };
    let alone = sections(&[wire]);
    assert!(!alone.is_empty());
    assert_eq!(sections(&[wire, other[0], other[1]]), alone);
    assert!(!alone.iter().any(|&(x, at, _, _)| x && at == 3010.0));
}

/// A pin's current leaves at its middle, and alone at either end of it, as
/// far in as half its width: each a node of its net's metal
/// (network_test.py's `test_a_pins_exits`).
#[test]
fn a_pin_s_exits() {
    let tech = tech();
    let mut sketch = Sketch::default();
    sketch.add("m1", rect(0, 0, 4000, 400), "a");
    sketch.pin("a", "m1", rect(0, 0, 4000, 400));
    sketch.add("m1", rect(10000, 0, 10400, 4000), "b");
    sketch.pin("b", "m1", rect(10000, 0, 10400, 4000));
    let built = sketch.networks(&tech).expect("the networks");
    for (net, ends, at) in [
        ("a", ["left", "right"], "pin m1 (0, 0)-(4, 0.4) um"),
        ("b", ["lower", "upper"], "pin m1 (10, 0)-(10.4, 4) um"),
    ] {
        let network = built.iter().find(|n| n.net == net).expect("the net");
        let [exits] = &network.pins[..] else {
            panic!("{net}: {} pins, not one", network.pins.len());
        };
        let names: Vec<&str> = exits.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                format!("{at} alone, at its middle"),
                format!("{at} alone, at its {} end", ends[0]),
                format!("{at} alone, at its {} end", ends[1]),
            ]
        );
        assert!(exits.iter().all(|e| e.nodes.len() == 1), "{net}");
        let nodes: HashSet<&Vec<i64>> = exits.iter().map(|e| &e.nodes).collect();
        assert_eq!(nodes.len(), 3, "{net}");
    }
}

/// A capacitor's current enters each plate at the cells of its mesh under
/// the top plate, each by its area there, which add up to the top plate's
/// (network_test.py's `test_a_capacitors_plates_let_its_current_in_by_area`).
#[test]
fn a_capacitor_s_plates_let_its_current_in_by_area() {
    let tech = tech();
    let mut sketch = Sketch::default();
    sketch.add("m4", rect(0, 0, 14000, 14000), "b");
    sketch.add("capm", rect(2000, 2000, 12000, 12000), "a");
    let built = sketch.networks(&tech).expect("the networks");
    let shapes = sketch.shapes.len() as i64;
    for (net, key) in [("a", 1), ("b", shapes + 1)] {
        let network = built.iter().find(|n| n.net == net).expect("the net");
        let keys: Vec<i64> = network.contacts.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, [key], "{net}");
        let area: f64 = (network.contacts[0].1.iter())
            .map(|(_, amount)| match amount {
                Amount::Int(n) => *n as f64,
                Amount::Float(f) => *f,
            })
            .sum();
        assert!((area - 1e8).abs() <= 1.0, "{net}: {area}");
    }
}

/// A contact on diffusion of no implant, or of two, is refused
/// (network_test.py's `test_a_contact_on_diffusion_of_one_implant`).
#[test]
fn a_contact_on_diffusion_of_one_implant() {
    let tech = tech();
    for (implants, found) in [
        (&[][..], "no implant"),
        (&["nplus", "pplus"][..], "nplus and pplus"),
    ] {
        let mut sketch = Sketch::default();
        sketch.add("diff", rect(0, 0, 1000, 1000), "a");
        for implant in implants {
            sketch.add(implant, rect(-200, -200, 1200, 1200), "");
        }
        sketch.add("contact", rect(390, 390, 610, 610), "a");
        sketch.add("m1", rect(0, 0, 1000, 1000), "a");
        let words = refused(sketch.networks(&tech));
        let expected = format!(
            "the contact of a at (0.39, 0.39)-(0.61, 0.61) um is on diffusion with {found}, \
             not one"
        );
        assert!(words.contains(&expected), "{words}");
    }
}

/// A net of one shape that meshes as one cell has a network of no edge,
/// its arrays empty: built, not left out (network_test.py's
/// `test_an_empty_network_s_arrays_are_the_python_s`, whose NumPy arrays
/// went with the binding).
#[test]
fn a_net_of_one_cell_has_a_network_of_no_edge() {
    let tech = tech();
    let mut sketch = Sketch::default();
    sketch.add("m1", rect(0, 0, 100, 100), "a");
    let network = sketch.network(&tech, "a");
    let sizes = (
        network.a.len(),
        network.b.len(),
        network.face_layer.len(),
        network.face_factor.len(),
    );
    assert_eq!(sizes, (0, 0, 0, 0));
    assert!(network.cuts.is_empty());
}

/// Each golden cell's networks, every field, or the words of what their
/// build raised, are what record_network_goldens recorded of them
/// (network_golden_test.py's `test_each_cell_s_networks_are_the_python_s_bit_for_bit`,
/// whose goldens were network.py's, held through the crate's binding to
/// these cells until these were recorded).
#[test]
fn each_golden_cell_s_networks_are_as_recorded() {
    let tech = tech();
    let recorded = network_goldens::GOLDENS;
    let names: Vec<&str> = network_golden_cells::FIXTURES
        .iter()
        .map(|(n, _)| *n)
        .collect();
    let goldens: Vec<&str> = recorded.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, goldens);
    for ((name, made), (_, golden)) in network_golden_cells::FIXTURES.iter().zip(recorded) {
        let found = network_golden_cells::golden(&made(&tech));
        assert_eq!(found, *golden, "{name}");
    }
}

/// A clone of a golden cell's networks describes as they do: a `Network`
/// holds nothing but its fields (network_golden_test.py's
/// `test_a_copy_a_pickle_and_a_dict_are_the_python_s_too`, of the Python's
/// deep copy, pickle and dict, which the crate's networks have none of).
#[test]
fn a_clone_of_a_golden_cell_s_networks_is_as_recorded() {
    let tech = tech();
    for ((name, made), (_, golden)) in network_golden_cells::FIXTURES
        .iter()
        .zip(network_goldens::GOLDENS)
    {
        let found = made(&tech);
        if found.is_err() {
            continue;
        }
        assert_eq!(
            network_golden_cells::golden(&found.clone()),
            *golden,
            "{name}"
        );
    }
}
