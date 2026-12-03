// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// What doesn't add up to nothing, at its worst time: the first of the
/// largest that is over, a value broadcast to every time; none where
/// what the floor left out covers it.
#[test]
fn what_doesn_t_add_up() {
    assert_eq!(unbalanced(&[0.0], &[1.0], &[0.0]), Ok(None));
    assert_eq!(unbalanced(&[1e-9], &[1e-9], &[0.0]), Ok(Some(1e-9)));
    // Within KCL_TOLERANCE of its scale.
    assert_eq!(unbalanced(&[1e-9], &[2e-6], &[0.0]), Ok(None));
    // Under the floor.
    assert_eq!(unbalanced(&[5e-13], &[5e-13], &[0.0]), Ok(None));
    // Left out: 1.001 times it is tolerated.
    assert_eq!(unbalanced(&[1e-9], &[1e-9], &[1e-9]), Ok(None));
    assert_eq!(
        unbalanced(&[1e-9, -3e-9, 3e-9], &[1e-9], &[0.0]),
        Ok(Some(-3e-9))
    );
    assert_eq!(
        unbalanced(&[2e-9], &[0.0, 1.0, 0.0], &[0.0]),
        Ok(Some(2e-9))
    );
    // NumPy's broadcast: a value to every time, none at all of no time, and
    // its ValueError of two others that differ.
    assert_eq!(unbalanced(&[], &[], &[0.0]), Ok(None));
    assert_eq!(unbalanced(&[2e-9, 3e-9], &[1e-9], &[0.0]), Ok(Some(3e-9)));
    assert_eq!(
        unbalanced(&[1e-9, 1e-9], &[1.0, 1.0, 1.0], &[0.0]),
        Err(Raised::Value(
            "shape mismatch: objects cannot be broadcast to a single shape.  Mismatch is \
             between arg 0 with shape (2,) and arg 1 with shape (3,)."
                .to_string()
        ))
    );
}

/// Python's `max`: the first stays where the next isn't larger, a NaN
/// first among them.
#[test]
fn python_s_max() {
    assert_eq!(python_max(1.0, 2.0), 2.0);
    assert!(python_max(f64::NAN, 2.0).is_nan());
    assert_eq!(python_max(2.0, f64::NAN), 2.0);
    assert_eq!(python_max_of([], 0.0), 0.0);
    assert_eq!(python_max_of([-1.0, -2.0], 0.0), -1.0);
}

/// A CSR row of triplets: its columns sorted, a column's values summed.
#[test]
fn a_row_of_triplets() {
    assert_eq!(
        canonical(vec![(3, 1.0), (1, 2.0), (3, -1.0)]),
        vec![(1, 2.0), (3, 0.0)]
    );
}

/// A cross-section's row of the crossing's product: its faces' rows, by
/// column in the order first met, the sums of nought left out, stored from
/// the last met to the first, as SciPy's `csr_matmat` stores them.
#[test]
fn a_cross_section_s_row_as_scipy_s() {
    let network = Network {
        sections: vec![
            Section {
                layer: "metal1".to_string(),
                span: Span::Axis {
                    axis: Axis::X,
                    at: 0.0,
                    low: 0.0,
                    high: 1.0,
                },
            };
            2
        ],
        // Section 0 crosses faces 1 and 0, face 1 twice; section 1 face 2.
        rows: vec![0, 0, 0, 1],
        columns: vec![1, 0, 1, 2],
        ..Default::default()
    };
    let faces = vec![
        vec![(0, 1.0), (2, -1.0)],
        vec![(2, 3.0), (5, -3.0)],
        vec![(4, 2.0), (4, -2.0)],
    ];
    let found = crossing_product(&network, &faces);
    // Face 0 met first: columns 0, 2; then face 1, twice: 2, 5. Column 2
    // sums -1 + 6 = 5.
    assert_eq!(found[0], vec![(5, -6.0), (2, 5.0), (0, 1.0)]);
    // A column that sums to nought is left out.
    assert_eq!(found[1], vec![]);
}

/// Places from the largest figure down, each next the first by position
/// of those tied with the largest left.
#[test]
fn places_from_the_worst_down() {
    let value = [3.0, 5.0, 5.0 * (1.0 + 1e-7), 4.0];
    assert_eq!(ordered(&[3, 2, 1, 0], &value, 0.0), vec![1, 2, 3, 0]);
}

/// A run of metal covers the span between two cross-sections where its
/// rectangles leave no hole in it.
#[test]
fn a_run_covered_and_broken() {
    let rects = [
        Rect {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 4,
        },
        Rect {
            x0: 10,
            y0: 0,
            x1: 20,
            y1: 4,
        },
    ];
    let indexed = |rects: &[Rect]| {
        let mut index = Index::default();
        for (k, r) in rects.iter().enumerate() {
            index.add(k, r).expect("indexed");
        }
        index
    };
    let strip = |last: f64| Strip {
        axis: Axis::X,
        first: 2.0,
        last,
        low: 0.0,
        high: 4.0,
    };
    assert!(covered(&rects, &indexed(&rects), &strip(18.0)));
    assert!(!covered(&rects[..1], &indexed(&rects[..1]), &strip(18.0)));
}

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

/// sky130A's descriptor, of the test's runfiles.
fn sky130() -> pdk_rust_proto::ledare::Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("SKY130A").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// The limits of each figure that each PDK holds a current to: gf180mcuD
/// holds a reversing current's average over the direction with the higher
/// peak to its bidirectional limit, and gives no RMS limit; sky130A, which
/// gives no bidirectional limit, each direction's average to its steady
/// limit, and its metals' RMS to their RMS limit; a layer that no source
/// limits is reported by its values, 0, NaN where a figure doesn't apply
/// (figures_test.py's `test_the_limits_that_each_pdk_holds_a_current_to`,
/// of figures.py's copy of `figure_limits`, which went).
#[test]
fn the_limits_that_each_pdk_holds_a_current_to() {
    let gf180 = Tech::new(gf180()).expect("gf180mcuD's rules");
    let sky130 = Tech::new(sky130()).expect("sky130A's rules");
    let nan = f64::NAN;
    for (tech, celsius, layer, below, expected) in [
        (&gf180, 125.0, "m1", "", [0.67, 1.0, nan, nan]),
        (&gf180, 125.0, "contact", "poly", [0.14, 0.21, nan, nan]),
        (&gf180, 125.0, "capm", "", [0.0, nan, 0.0, nan]),
        (&sky130, 90.0, "m1", "", [2.8, nan, 2.8, 6.1]),
        (&sky130, 90.0, "via1", "", [0.29, nan, 0.29, nan]),
        (&sky130, 90.0, "li", "", [0.0, nan, 0.0, nan]),
    ] {
        let found = figure_limits(tech, celsius, layer, below).expect("its limits");
        assert!(
            found
                .iter()
                .zip(expected)
                .all(|(f, e)| *f == e || (f.is_nan() && e.is_nan())),
            "{layer}: {found:?} against {expected:?}"
        );
    }
}

/// A cell of shapes, (layer, rectangle, net) each, and pins, (net, layer,
/// rectangle) each, as the network reads it.
fn cell_of(shapes: &[(&str, Rect, &str)], pins: &[(&str, &str, Rect)]) -> Cell {
    Cell {
        shapes: (shapes.iter())
            .map(|(layer, rect, net)| crate::Shape {
                layer: (*layer).into(),
                rect: *rect,
                net: (*net).into(),
            })
            .collect(),
        pins: (pins.iter())
            .map(|(net, layer, rect)| crate::Pin {
                net: (*net).into(),
                layer: (*layer).into(),
                rect: *rect,
            })
            .collect(),
        faces: Vec::new(),
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// testing.py's `contacted`: diffusion of `net` over `at`, in its implant,
/// with one contact at its middle.
fn contacted(shapes: &mut Vec<(&'static str, Rect, &'static str)>, net: &'static str, at: Rect) {
    shapes.push(("diff", at, net));
    shapes.push((
        "nplus",
        rect(at.x0 - 200, at.y0 - 200, at.x1 + 200, at.y1 + 200),
        "",
    ));
    let (cx, cy) = ((at.x0 + at.x1) / 2, (at.y0 + at.y1) / 2);
    shapes.push(("contact", rect(cx - 110, cy - 110, cx + 110, cy + 110), net));
}

/// network.py's `_rules` of `tech` and the cell's shapes.
fn rules_of(tech: &Tech, cell: &Cell) -> Rules {
    let wires: Vec<String> = tech.wires().into_iter().map(String::from).collect();
    let mut cuts = HashMap::new();
    for shape in cell.shapes.iter().filter(|s| !s.net.is_empty()) {
        if tech.is_cut(&shape.layer) {
            let cut = tech.cut(&shape.layer).expect("a cut");
            cuts.insert(
                shape.layer.to_string(),
                crate::CutRule {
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

/// What enters `region`s at a DC state, or at each of `times`, each its
/// sizes the same.
fn entering(times: Option<Vec<f64>>, amperes: &[(i64, Vec<f64>)]) -> Entering {
    Entering {
        state: "on".to_string(),
        condition: String::new(),
        times,
        amperes: amperes.to_vec(),
        gross: amperes
            .iter()
            .map(|(r, v)| (*r, v.iter().map(|a| a.abs()).collect()))
            .collect(),
        left_out: HashMap::new(),
    }
}

/// `cell` measured at a junction of 125 °C, on gf180mcuD.
fn measured(
    cell: &Cell,
    held: &[(String, String)],
    states: &[Entering],
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    measure_entering(
        cell,
        held,
        &rules_of(&tech, cell),
        &tech,
        125.0,
        states,
        1.0,
        3.0,
    )
}

/// A period of no times, of a region that no contact joins and no left-out
/// entry of its own: broadcast as NumPy broadcasts, no time at all, and so
/// no problem; where a net's regions have currents of no time, a
/// ValueError, in the words that figures.py's binding used.
#[test]
fn a_period_of_no_times() {
    // Of a net of no region, the loose diffusion's alone.
    let loose = cell_of(
        &[
            ("m1", rect(0, 0, 5000, 400), "a"),
            ("diff", rect(0, 5000, 400, 5400), "b"),
        ],
        &[("a", "m1", rect(4600, 0, 5000, 400))],
    );
    let found = measured(
        &loose,
        &[],
        &[entering(Some(Vec::new()), &[(1, Vec::new())])],
    );
    let (nets, problems) = found.expect("measured");
    assert!(nets.is_empty() && problems.is_empty());
    // Of a net whose region has currents of no time.
    let mut shapes = vec![("m1", rect(0, 0, 5000, 400), "a")];
    contacted(&mut shapes, "a", rect(70, 70, 360, 360));
    let cell = cell_of(&shapes, &[("a", "m1", rect(4600, 0, 5000, 400))]);
    let into_a = entering(Some(Vec::new()), &[(0, Vec::new())]);
    let found = measured(&cell, &[], &[into_a]);
    assert!(
        matches!(&found, Err(Refused::Raised(Raised::Value(words))) if words == "currents of 0 times at 0 times"),
        "{found:?}"
    );
}

/// A net of a contacted region of current, 1 mA, into m1 that leads out of
/// a pin at its far end.
fn fed() -> (Cell, Vec<Entering>) {
    let mut shapes = vec![("m1", rect(0, 0, 5000, 400), "a")];
    contacted(&mut shapes, "a", rect(70, 70, 360, 360));
    let cell = cell_of(&shapes, &[("a", "m1", rect(4600, 0, 5000, 400))]);
    (cell, vec![entering(None, &[(1, vec![1e-3])])])
}

/// A contact of no resistance: Python's ZeroDivisionError of a cut's
/// conductance, as network.py's `conductances` divided by it.
#[test]
fn a_contact_of_no_resistance() {
    use pdk_rust_proto::ledare::electromigration::Answer;
    let mut pdk = gf180();
    let Some(Answer::Limits(limits)) = &mut pdk
        .signoff
        .get_or_insert_default()
        .electromigration
        .get_or_insert_default()
        .answer
    else {
        panic!("gf180mcuD gives its limits");
    };
    for resistance in limits
        .resistances
        .iter_mut()
        .filter(|r| r.layer == "contact")
    {
        resistance.typical.get_or_insert_default().value = Some(0.0);
    }
    let tech = Tech::new(pdk).expect("the rules");
    let (cell, states) = fed();
    let found = measure_entering(
        &cell,
        &[],
        &rules_of(&tech, &cell),
        &tech,
        125.0,
        &states,
        1.0,
        3.0,
    );
    assert!(
        matches!(&found, Err(Refused::Raised(Raised::ZeroDivision(words))) if words == "float division by zero"),
        "{found:?}"
    );
}

/// Holders of fewer shapes than the cell's: Python's IndexError, as
/// network.py's `_network_of` looked a shape's up.
#[test]
fn holders_of_fewer_shapes_than_the_cell_s() {
    let (cell, states) = fed();
    let held = [("X1".to_string(), "n".to_string())];
    let found = measured(&cell, &held, &states);
    assert!(
        matches!(&found, Err(Refused::Raised(Raised::Index(words))) if words == "list index out of range"),
        "{found:?}"
    );
    let all = vec![("X1".to_string(), "n".to_string()); cell.shapes.len()];
    measured(&cell, &all, &states).expect("measured");
}

/// The network of net `net` of `cell`, on gf180mcuD's rules.
fn network_of(cell: &Cell, net: &str) -> Network {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let mut found = None;
    crate::each_network(cell, &rules_of(&tech, cell), 1.0, 3.0, None, |n| {
        if n.net == net {
            found = Some(n);
        }
        Ok::<(), Raised>(())
    })
    .map_err(|_| ())
    .expect("the networks");
    found.expect("the net's network")
}

/// testing.py's `wired`: m1 of net "a" over `rects`, its pins over `pins`,
/// and a contact on diffusion under the first rectangle's middle.
fn wired(rects: &[Rect], pins: &[Rect]) -> Cell {
    let first = rects[0];
    let (cx, cy) = ((first.x0 + first.x1) / 2, (first.y0 + first.y1) / 2);
    let mut shapes = Vec::new();
    contacted(
        &mut shapes,
        "a",
        rect(cx - 180, cy - 180, cx + 180, cy + 180),
    );
    for r in rects {
        shapes.push(("m1", *r, "a"));
    }
    let pins: Vec<(&str, &str, Rect)> = pins.iter().map(|r| ("a", "m1", *r)).collect();
    cell_of(&shapes, &pins)
}

/// What is kept of `network`'s cross-sections and cuts after one state, "on"
/// at the typical resistances through "the pin", puts `section` of each
/// cross-section's limit of 1 through it and `cut` of each cut's.
fn kept(network: &Network, section: f64, cut: f64) -> Worst {
    kept_each(network, &vec![section; network.sections.len()], cut)
}

/// `kept`, each cross-section's figure its own of `sections`.
fn kept_each(network: &Network, sections: &[f64], cut: f64) -> Worst {
    let mut worst = Worst {
        section: Store::of(network.sections.len()).expect("kept"),
        cut: Store::of(network.cuts.len()).expect("kept"),
        by: vec![(0, "typical", "the pin".to_string(), 0)],
    };
    let record = |store: &mut Store, values: &[f64]| {
        let rows = values.len();
        let ones = vec![1.0; rows];
        let value = worst::Matrix {
            values,
            rows,
            columns: 1,
        };
        let limits = worst::Matrix {
            values: &ones,
            rows,
            columns: 1,
        };
        store.record(value, limits, 0).expect("recorded");
    };
    record(&mut worst.section, sections);
    record(&mut worst.cut, &vec![cut; network.cuts.len()]);
    worst
}

/// The state that `kept` names.
fn on() -> Vec<Entering> {
    vec![entering(None, &[])]
}

/// Of places tied with the judged one, the first of its verdict, over its
/// limit or not, names it; and where the largest of tied figures is over
/// its limit, the judged place is one over it, though an earlier is within
/// rounding of it under the limit.
#[test]
fn a_named_place_is_of_its_verdict() {
    let key = [1.0 - 5e-8, 1.0 + 5e-8, 1.0 + 6e-8];
    let limit = [1.0; 3];
    let judged = first_worst(&[0, 1, 2], &key, &limit);
    assert_eq!(judged, 2);
    assert_eq!(first_named(&[0, 1, 2], judged, &key, &key, &limit, 0.0), 1);
    let under = [0.9, 0.9 + 5e-8, 0.9 + 6e-8];
    let judged = first_worst(&[0, 1, 2], &under, &limit);
    assert_eq!(
        first_named(&[0, 1, 2], judged, &under, &under, &limit, 0.0),
        0
    );
    // A tie across the limit judges the place over it.
    let across = [1.0 - 1e-10, 1.0 + 1e-10];
    assert_eq!(first_worst(&[0, 1], &across, &[1.0, 1.0]), 1);
}

/// The judged figures are a wire's where its own aren't them.
#[test]
fn the_judged_figures_are_given_where_they_differ() {
    let mut wire = WireCurrent {
        value_ma: 1.2,
        limit_ma: 1.0,
        ratio: 1.2,
        ..Default::default()
    };
    judge(&mut wire, 1.2, 1.0);
    assert_eq!(wire.judged_value_ma, None);
    judge(&mut wire, 1.2000003, 1.0);
    assert_eq!(
        (
            wire.judged_value_ma,
            wire.judged_limit_ma,
            wire.judged_ratio
        ),
        (Some(1.2000003), Some(1.0), Some(1.2000003))
    );
    // A NaN is never its own.
    let mut nan = WireCurrent {
        value_ma: f64::NAN,
        limit_ma: 1.0,
        ratio: f64::NAN,
        ..Default::default()
    };
    judge(&mut nan, f64::NAN, 1.0);
    assert!(nan.judged_value_ma.is_some_and(f64::is_nan));
}

/// A place is named by the first of its figures tied with its most, where
/// its names give one; else, and where a figure isn't finite, by what was
/// judged.
#[test]
fn naming_and_its_fallbacks() {
    let mut store = Store::of(1).expect("kept");
    let value = [1.0, 1.0 + 5e-7];
    store
        .record(
            worst::Matrix {
                values: &value,
                rows: 1,
                columns: 2,
            },
            worst::Matrix {
                values: &[2.0],
                rows: 1,
                columns: 1,
            },
            0,
        )
        .expect("recorded");
    // Judged the larger beyond rounding, named the first of those tied.
    assert_eq!(store.by[0], 1);
    assert_eq!(naming(&store, 0, store.names.zero()), (1.0, 2.0, 0));
    // A figure that isn't finite names itself, as it was judged.
    let mut infinite = Store::of(1).expect("kept");
    infinite
        .record(
            worst::Matrix {
                values: &[f64::INFINITY],
                rows: 1,
                columns: 1,
            },
            worst::Matrix {
                values: &[2.0],
                rows: 1,
                columns: 1,
            },
            0,
        )
        .expect("recorded");
    assert_eq!(naming(&infinite, 0, 0.0), (f64::INFINITY, 2.0, 0));
    // A place that no figure names, its judged figures.
    let mut unnamed = Store::of(1).expect("kept");
    (
        unnamed.key[0],
        unnamed.value[0],
        unnamed.limit[0],
        unnamed.by[0],
    ) = (0.5, 0.5, 1.0, 7);
    assert_eq!(naming(&unnamed, 0, 0.0), (0.5, 1.0, 7));
}

/// The one holder of every shape that a place crosses, or none where they
/// are of more than one, or of none.
#[test]
fn the_one_holder_or_none() {
    let x1 = ("X1".to_string(), "n".to_string());
    let x2 = ("X2".to_string(), "n".to_string());
    assert_eq!(only([&x1].into_iter().collect()), x1);
    assert_eq!(only([&x1, &x1].into_iter().collect()), x1);
    assert_eq!(only([&x1, &x2].into_iter().collect()), Default::default());
    assert_eq!(only(HashSet::new()), Default::default());
}

/// Where the current leaves a piece: every pin on it joined at its
/// middle, where there is more than one, then each alone at its middle
/// and either end; an end of a pin off the piece that its middle is on is
/// refused.
#[test]
fn where_the_current_leaves_a_piece() {
    let exit = |node: i64, name: &str| Exit {
        nodes: vec![node],
        name: name.to_string(),
    };
    let pin = |node: i64, end: i64, name: &str| {
        [
            exit(node, &format!("{name} middle")),
            exit(end, &format!("{name} left")),
            exit(node, &format!("{name} right")),
        ]
    };
    let network = Network {
        net: "a".to_string(),
        nodes: 5,
        pins: vec![pin(3, 3, "b"), pin(1, 1, "a"), pin(4, 4, "off")],
        ..Default::default()
    };
    let member = [false, true, false, true, false];
    let found = exits(&network, &member).expect("exits");
    let names: Vec<&str> = found.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "every pin joined, at its middle",
            "b middle",
            "b left",
            "b right",
            "a middle",
            "a left",
            "a right"
        ]
    );
    assert_eq!(found[0].nodes, vec![1, 3]);
    // One pin alone, without the joined exit.
    let alone = [false, true, false, false, false];
    assert_eq!(exits(&network, &alone).expect("exits").len(), 3);
    let network = Network {
        net: "a".to_string(),
        nodes: 3,
        pins: vec![pin(1, 2, "p")],
        ..Default::default()
    };
    assert_eq!(
        exits(&network, &[false, true, false]),
        Err(Raised::Electromigration(
            "a: its p left isn't on the piece of its metal that the pin's middle is on".to_string()
        ))
    );
}

/// A piece that the solve refuses, of a conductance that isn't a number,
/// is the solve's refusal (`solve::Error`); a current that isn't a
/// number carries nothing, as what a net carries is of its currents above
/// nought and those below it, and the net isn't measured.
#[test]
fn the_solve_s_refusals() {
    use pdk_rust_proto::ledare::electromigration::Answer;
    let mut pdk = gf180();
    let signoff = pdk.signoff.get_or_insert_default();
    let Some(Answer::Limits(limits)) = &mut signoff.electromigration.get_or_insert_default().answer
    else {
        panic!("gf180mcuD gives its limits");
    };
    for resistance in limits.resistances.iter_mut().filter(|r| r.layer == "m1") {
        resistance.typical.get_or_insert_default().value = Some(f64::NAN);
    }
    let tech = Tech::new(pdk).expect("the rules");
    let (cell, states) = fed();
    let rules = rules_of(&tech, &cell);
    let found = measure_entering(&cell, &[], &rules, &tech, 125.0, &states, 1.0, 3.0);
    assert!(
        matches!(found, Err(Refused::Solve(solve::Error::NotFinite(_)))),
        "{found:?}"
    );
    let nan = entering(None, &[(1, vec![f64::NAN])]);
    let (nets, _) = measured(&cell, &[], &[nan]).expect("measured");
    assert!(nets.is_empty());
}

/// An L whose every cross-section is at twice its limit: its worst, the
/// first of them, and its two arms over the limit, a wire each; its contact
/// within its limit, the layer's worst, over none.
#[test]
fn an_l_s_arms_are_two_wires() {
    let cell = wired(
        &[rect(0, 0, 10000, 400), rect(9600, 0, 10000, 10000)],
        &[rect(9600, 9000, 10000, 10000)],
    );
    let network = network_of(&cell, "a");
    let worst = kept(&network, 2.0, 0.5);
    let found = layers(
        &network,
        &worst,
        &Drawn::of(&network, &cell, &[]),
        &held(&on()),
    )
    .expect("layers");
    let layers: Vec<&str> = found.iter().map(|l| l.layer.as_str()).collect();
    assert_eq!(layers, ["m1", "contact"]);
    let m1 = &found[0];
    let w = m1.worst.as_option().expect("a worst");
    assert_eq!(
        (w.ratio, w.state.as_str(), w.exit.as_str()),
        (2.0, "on", "the pin")
    );
    assert_eq!(m1.over.len(), 2);
    let first = &network.sections[0];
    let (x, y) = first.middle();
    assert_eq!(
        (w.x_um, w.y_um, w.width_um),
        (x / 1000.0, y / 1000.0, first.length() / 1000.0)
    );
    let contact = &found[1];
    let c = contact.worst.as_option().expect("a worst");
    assert_eq!((c.value_ma, c.cuts, c.below.as_str()), (0.5, 1, "diff"));
    assert!(contact.over.is_empty());
}

/// Near-tied places keep the first, however their figures round, without
/// hiding a failure where a near tie straddles the limit.
#[test]
fn near_tied_places_keep_the_first_without_hiding_a_failure() {
    let mut shapes = vec![("m1", rect(0, 0, 10000, 400), "a")];
    for x in [1000, 9000] {
        contacted(&mut shapes, "a", rect(x - 180, 20, x + 180, 380));
    }
    let cell = cell_of(&shapes, &[]);
    let network = network_of(&cell, "a");
    assert!(network.sections.len() > 1 && network.cuts.len() > 1);
    let mut worst = kept(&network, 2.0, 2.0);
    let drawn = Drawn::of(&network, &cell, &[]);
    let places = |found: &[LayerCurrent]| -> Vec<(f64, f64)> {
        found.iter().map(|l| (l.worst.x_um, l.worst.y_um)).collect()
    };
    let over = |found: &[LayerCurrent]| -> Vec<(u64, u64)> {
        let mut found: Vec<(u64, u64)> = (found[0].over.iter())
            .map(|w| (w.x_um.to_bits(), w.y_um.to_bits()))
            .collect();
        found.sort();
        found
    };
    let initial = layers(&network, &worst, &drawn, &held(&on())).expect("layers");
    for delta in [1e-10, -1e-10] {
        for store in [&mut worst.section, &mut worst.cut] {
            store.key[0] = 2.0 * (1.0 + delta);
            store.value[0] = 2.0 * (1.0 + delta);
        }
        let found = layers(&network, &worst, &drawn, &held(&on())).expect("layers");
        assert_eq!(places(&found), places(&initial));
        assert_eq!(over(&found), over(&initial));
    }
    // A near tie straddling the limit still reports the failure.
    for store in [&mut worst.section, &mut worst.cut] {
        let last = store.key.len() - 1;
        for k in 0..=last {
            let figure = if k == last { 1.0 + 1e-10 } else { 1.0 - 1e-10 };
            store.key[k] = figure;
            store.value[k] = figure;
        }
    }
    let found = layers(&network, &worst, &drawn, &held(&on())).expect("layers");
    for layer in &found {
        assert!(layer.worst.ratio > 1.0, "{}", layer.layer);
        assert_eq!(layer.over.len(), 1, "{}", layer.layer);
    }
}

/// The wires over their limits are listed from the worst down, whatever
/// their places' order.
#[test]
fn over_limit_wires_from_the_worst_down() {
    let cell = wired(
        &[rect(0, 0, 10000, 400), rect(9600, 0, 10000, 10000)],
        &[rect(9600, 9000, 10000, 10000)],
    );
    let network = network_of(&cell, "a");
    let drawn = Drawn::of(&network, &cell, &[]);
    let every: Vec<usize> = (0..network.sections.len()).collect();
    let arms = wires(&network, &every, &drawn).expect("wires");
    assert_eq!(arms.len(), 2);
    // The arm of the first place carries less than the other.
    let first = (arms.iter())
        .position(|w| w.contains(&0))
        .expect("the first's arm");
    let mut figures = vec![2.0; network.sections.len()];
    for &k in &arms[1 - first] {
        figures[k] = 3.0;
    }
    let worst = kept_each(&network, &figures, 0.5);
    let found = layers(&network, &worst, &drawn, &held(&on())).expect("layers");
    let ratios: Vec<f64> = found[0].over.iter().map(|w| w.ratio).collect();
    assert_eq!(ratios, [3.0, 2.0]);
}

/// A cut layer of a wire layer's name takes its place among the layers,
/// as the Python's dict of layers kept it.
#[test]
fn a_cut_layer_of_a_wire_layer_s_name_takes_its_place() {
    let network = Network {
        net: "a".to_string(),
        nodes: 2,
        cuts: vec![crate::Cut {
            layer: "x".to_string(),
            below: "diff".to_string(),
            implant: String::new(),
            x_nm: 0.0,
            y_nm: 0.0,
            shapes: vec![0],
        }],
        sections: vec![
            Section {
                layer: "x".to_string(),
                span: Span::Axis {
                    axis: Axis::X,
                    at: 0.0,
                    low: 0.0,
                    high: 10.0,
                },
            },
            Section {
                layer: "y".to_string(),
                span: Span::Axis {
                    axis: Axis::X,
                    at: 0.0,
                    low: 0.0,
                    high: 10.0,
                },
            },
        ],
        shapes: vec![("x".to_string(), vec![0])],
        ..Default::default()
    };
    let cell = cell_of(&[("x", rect(0, 0, 10, 10), "a")], &[]);
    let worst = kept(&network, 0.5, 0.25);
    let found = layers(
        &network,
        &worst,
        &Drawn::of(&network, &cell, &[]),
        &held(&on()),
    )
    .expect("layers");
    let names: Vec<(&str, &str)> = (found.iter())
        .map(|l| (l.layer.as_str(), l.worst.below.as_str()))
        .collect();
    assert_eq!(names, [("x", "diff"), ("y", "")]);
}

/// What enters a region that no contact joins, as the Python looked it
/// up: a KeyError of a region of no sizes, an IndexError of one past the
/// cell's shapes.
#[test]
fn a_region_that_no_contact_joins_refused() {
    let (cell, _) = fed();
    let mut no_sizes = entering(None, &[(99, vec![1e-3])]);
    no_sizes.gross.clear();
    let found = measured(&cell, &[], &[no_sizes]);
    assert!(
        matches!(found, Err(Refused::Raised(Raised::Key(99)))),
        "{found:?}"
    );
    let found = measured(&cell, &[], &[entering(None, &[(99, vec![1e-3])])]);
    assert!(
        matches!(&found, Err(Refused::Raised(Raised::Index(words))) if words == "list index out of range"),
        "{found:?}"
    );
}

/// What a net carries and its figures over a period, refused as their
/// wrappers refused them: currents of other times than the period's, and a
/// period of no time.
#[test]
fn a_period_s_currents_refused() {
    assert_eq!(
        carried_over(&[0.0, 1.0], &[vec![1.0]]),
        Err(Raised::Value("currents of 1 times at 2 times".to_string()))
    );
    assert_eq!(carried_over(&[], &[]), Ok((0.0, 0.0)));
    let states = [entering(Some(Vec::new()), &[])];
    let held = held(&states);
    let ats = Ats {
        states: &held,
        amperes: vec![HashMap::new()],
        dc: &[],
        switching: &[0],
    };
    let period = Switching {
        i: 0,
        points: 0,
        carried: Ok((0.0, 0.0)),
        switched: vec![false],
    };
    assert_eq!(
        figures_over(&[1.0], &[&period], &[0], &ats),
        Err(Raised::Index(
            "index -1 is out of bounds for axis 0 with size 0".to_string()
        ))
    );
}

/// `states`, each held, as the measuring reads them.
fn held(states: &[Entering]) -> Vec<State<'_>> {
    states.iter().map(State::Held).collect()
}

/// A current of one value over an activity's period is that value at each
/// of its times, as measure.py's `_by_region` broadcast it; a current of
/// another number of times than the period's is NumPy's ValueError.
#[test]
fn a_constant_current_over_a_period() {
    let (cell, _) = fed();
    let times = Some(vec![0.0, 1e-9]);
    let constant = entering(times.clone(), &[(1, vec![1e-3])]);
    let (nets, problems) = measured(&cell, &[], &[constant]).expect("measured");
    assert_eq!((nets.len(), problems.len()), (1, 0));
    let each = entering(times.clone(), &[(1, vec![1e-3, 1e-3])]);
    let (alike, _) = measured(&cell, &[], &[each]).expect("measured");
    assert_eq!(nets, alike);
    let three = entering(times, &[(1, vec![1e-3; 3])]);
    let found = measured(&cell, &[], &[three]);
    assert!(
        matches!(&found, Err(Refused::Raised(Raised::Value(words)))
            if words == "operands could not be broadcast together with remapped shapes \
                         [original->remapped]: (3,)  and requested shape (2,)"),
        "{found:?}"
    );
}

/// What is left, less 1.001 times the sizes of the currents that the floor
/// left out, against 1 pA and 0.1 % of the sizes of the rest: 1.2 pA left
/// beside 0.4 pA left out could be 0.8 pA with it, under 1 pA, and 1.5 uA
/// of 1 mA beside 0.6 uA could be 0.9 uA of 1.0006 mA, within 0.1 %; 5 pA
/// beside 0.4 pA, or 2 uA of 1 mA beside 0.6 uA, couldn't. Each time held
/// to its own (measure_test.py's, of measure.py's `unbalanced`).
#[test]
fn what_the_floor_left_out_is_tolerated() {
    assert_eq!(unbalanced(&[1e-7], &[1e-3], &[0.0]), Ok(None));
    assert_eq!(unbalanced(&[1e-5], &[1e-3], &[0.0]), Ok(Some(1e-5)));
    assert_eq!(unbalanced(&[1e-12], &[0.0], &[0.0]), Ok(Some(1e-12)));
    assert_eq!(unbalanced(&[1e-7, 1e-5], &[1e-3, 1e-1], &[0.0]), Ok(None));
    assert_eq!(unbalanced(&[1.2e-12], &[1.2e-12], &[4e-13]), Ok(None));
    assert_eq!(unbalanced(&[-5e-12], &[5e-12], &[4e-13]), Ok(Some(-5e-12)));
    assert_eq!(unbalanced(&[1.5e-6], &[1e-3], &[6e-7]), Ok(None));
    assert_eq!(unbalanced(&[2e-6], &[1e-3], &[6e-7]), Ok(Some(2e-6)));
    let left = [1.2e-12, 5e-12, 1.2e-12];
    assert_eq!(
        unbalanced(&left, &left, &[4e-13, 4e-13, 0.0]),
        Ok(Some(5e-12))
    );
    assert_eq!(
        unbalanced(&[1.2e-12, 0.0], &[1.2e-12, 0.0], &[4e-13]),
        Ok(None)
    );
}

/// A cross-section's current in mA per um of its length, and a cut's in mA
/// a cut, from below, each row in its own unit (measure_test.py's, of
/// measure.py's `Units`).
#[test]
fn the_units_of_cross_sections_and_cuts() {
    let section = |high: f64| Section {
        layer: "m1".to_string(),
        span: Span::Axis {
            axis: Axis::X,
            at: 0.0,
            low: 0.0,
            high,
        },
    };
    let cut = |cuts: usize| crate::Cut {
        layer: "via1".to_string(),
        below: "m1".to_string(),
        implant: String::new(),
        x_nm: 0.0,
        y_nm: 0.0,
        shapes: (0..cuts).collect(),
    };
    let network = Network {
        sections: vec![section(400.0), section(200.0)],
        cuts: vec![cut(1), cut(4)],
        ..Default::default()
    };
    let units = Units::of(&network);
    assert_eq!(units.per_section, [2500.0, 5000.0]);
    assert_eq!(units.per_cut, [1000.0, 250.0]);
    let sections = units.scaled(&[vec![1e-3], vec![-2e-3]], &units.per_section, |v| v);
    assert_eq!(sections, [2.5, -10.0]);
    let cuts = units.scaled(&[vec![1e-3], vec![-1e-3]], &units.per_cut, f64::abs);
    assert_eq!(cuts, [1.0, 0.25]);
}

use electromigration_report_rust_proto::ledare::ElectromigrationReport;

// What measure_test.py held measure.py's `measure_entering` to, of cells of
// its own on gf180mcuD and what enters their regions, the crate's
// measuring that it called through the extension, which went with it
// (proposals/done/layout_in_rust.md, step 16j); and the cell of poly_test.py
// whose metal alone leaves a piece without a way out.

/// The typical corner and the nominal supply at 125 °C, as a condition's
/// description names them (testing.py's `TT`).
const TT: &str = "tt, 125 °C, vdd 3.3 V";

/// The fast corner and the highest supply at 125 °C.
const FF: &str = "ff, 125 °C, vdd 3.63 V";

/// A milliampere, in amperes.
const MA: f64 = 1e-3;

/// A cell drawn as testing.py's helpers draw one, shape by shape, each
/// shape's index its region.
#[derive(Clone, Default)]
struct Sketch {
    shapes: Vec<(String, Rect, String)>,
    pins: Vec<(String, String, Rect)>,
}

impl Sketch {
    /// A shape of `net` on `layer`, by its index.
    fn add(&mut self, layer: &str, at: Rect, net: &str) -> i64 {
        self.shapes.push((layer.to_string(), at, net.to_string()));
        (self.shapes.len() - 1) as i64
    }

    fn pin(&mut self, net: &str, layer: &str, at: Rect) {
        self.pins.push((net.to_string(), layer.to_string(), at));
    }

    /// testing.py's `diffusion`: diffusion of `net` over `at`, in its
    /// implant, with one contact at its middle, by its region.
    fn diffusion(&mut self, net: &str, at: Rect) -> i64 {
        let region = self.add("diff", at, net);
        self.add("nplus", at.grown(200, 200).expect("grown"), "");
        self.add("contact", centered(at.cx(), at.cy(), 220, 220), net);
        region
    }

    /// testing.py's `wired`: m1 of net a over `rects`, its pins over `pins`,
    /// and a contact on diffusion under the first rectangle's middle, region
    /// 0.
    fn wired(rects: &[Rect], pins: &[Rect]) -> Sketch {
        let mut found = Sketch::default();
        let first = rects[0];
        found.diffusion("a", centered(first.cx(), first.cy(), 360, 360));
        for at in rects {
            found.add("m1", *at, "a");
        }
        for at in pins {
            found.pin("a", "m1", *at);
        }
        found
    }

    /// testing.py's `without_pins`: a copy without `net`'s pins.
    fn without_pins(&self, net: &str) -> Sketch {
        let mut found = self.clone();
        found.pins.retain(|(n, _, _)| n != net);
        found
    }

    fn cell(&self) -> Cell {
        Cell {
            shapes: (self.shapes.iter())
                .map(|(layer, at, net)| crate::Shape {
                    layer: layer.as_str().into(),
                    rect: *at,
                    net: net.as_str().into(),
                })
                .collect(),
            pins: (self.pins.iter())
                .map(|(net, layer, at)| crate::Pin {
                    net: net.as_str().into(),
                    layer: layer.as_str().into(),
                    rect: *at,
                })
                .collect(),
            faces: Vec::new(),
        }
    }
}

fn centered(x: i64, y: i64, width: i64, height: i64) -> Rect {
    Rect::centered(x, y, width, height).expect("centred")
}

/// testing.py's `split`: net a's diffusion, 20 um long and 0.4 um wide at y
/// 2 um, with a contact at each end, each under a piece of m1 of its own:
/// the left one, from y 0 to the diffusion's top, which no pin leads out
/// of, and the right one, over its contact alone, with a pin. Its region.
fn split(cell: &mut Sketch) -> i64 {
    let at = rect(0, 2000, 20000, 2400);
    let region = cell.add("diff", at, "a");
    cell.add("nplus", at.grown(200, 200).expect("grown"), "");
    for x in [200, 19800] {
        cell.add("contact", centered(x, 2200, 220, 220), "a");
    }
    cell.add("m1", rect(0, 0, 400, 2400), "a");
    cell.add("m1", rect(19600, 2000, 20000, 2400), "a");
    cell.pin("a", "m1", rect(19600, 2000, 20000, 2400));
    region
}

/// testing.py's `loop`: two m1 pads of net a 20 um apart, the current
/// entering at a contact in the left one's middle and leaving at a pin over
/// the right one, joined by a path `narrow` wide on m1 along their top and
/// one `wide` wide along their bottom on `wide_layer`, which a via1 joins to
/// each pad where it isn't m1. Its contact's region.
fn looped(cell: &mut Sketch, narrow: i64, wide: i64, wide_layer: &str) -> i64 {
    let height = wide + 800 + narrow;
    let region = cell.diffusion("a", centered(1000, height / 2, 360, 360));
    cell.add("m1", rect(0, 0, 2000, height), "a");
    cell.add("m1", rect(22000, 0, 24000, height), "a");
    cell.add("m1", rect(2000, height - narrow, 22000, height), "a");
    if wide_layer == "m1" {
        cell.add("m1", rect(2000, 0, 22000, wide), "a");
    } else {
        cell.add(wide_layer, rect(0, 0, 24000, wide), "a");
        for x in [1000, 23000] {
            cell.add("via1", centered(x, wide / 2, 260, 260), "a");
        }
    }
    cell.pin("a", "m1", rect(22000, 0, 24000, height));
    region
}

/// What enters `amperes`' regions at the DC state `state` at `condition`,
/// each one device's current (measure_test.py's `_state`).
fn held_at(state: &str, condition: &str, amperes: &[(i64, f64)]) -> Entering {
    Entering {
        state: state.to_string(),
        condition: condition.to_string(),
        times: None,
        amperes: amperes.iter().map(|&(r, a)| (r, vec![a])).collect(),
        gross: amperes.iter().map(|&(r, a)| (r, vec![a.abs()])).collect(),
        left_out: HashMap::new(),
    }
}

/// What enters `amperes`' regions over the activity `state`'s period at
/// `condition`, at each of `times`, each one device's current.
fn over_at(state: &str, condition: &str, times: &[f64], amperes: &[(i64, Vec<f64>)]) -> Entering {
    Entering {
        state: state.to_string(),
        condition: condition.to_string(),
        times: Some(times.to_vec()),
        amperes: amperes.to_vec(),
        gross: (amperes.iter())
            .map(|(r, a)| (*r, a.iter().map(|v| v.abs()).collect()))
            .collect(),
        left_out: HashMap::new(),
    }
}

/// measure.py's `measure_entering` of `cell`, named `name`, at 125 °C on
/// gf180mcuD, its metal meshed within `size`: the report as it wrote it,
/// its header, the DC states and the activities by their first entries,
/// the column's temperature and the crate's nets; and the problems.
fn report_of(
    name: &str,
    cell: &Sketch,
    states: &[Entering],
    size: f64,
) -> (ElectromigrationReport, Vec<String>) {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let drawn = cell.cell();
    let (nets, problems) = measure_entering(
        &drawn,
        &[],
        &rules_of(&tech, &drawn),
        &tech,
        125.0,
        states,
        size,
        crate::MESH_ASPECT,
    )
    .expect("measured");
    let names = |dc: bool| -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for state in states.iter().filter(|s| s.times.is_none() == dc) {
            if !found.contains(&state.state) {
                found.push(state.state.clone());
            }
        }
        found
    };
    let report = ElectromigrationReport {
        cell: name.to_string(),
        pdk: "gf180mcuD".to_string(),
        temperature_c: 125.0,
        limits_c: limits_c(&tech, 125.0).expect("a column"),
        states: names(true),
        activities: names(false),
        nets,
        ..Default::default()
    };
    (report, problems)
}

/// `report_of` at the default mesh.
fn measured_at(
    name: &str,
    cell: &Sketch,
    states: &[Entering],
) -> (ElectromigrationReport, Vec<String>) {
    report_of(name, cell, states, crate::MESH_SIZE)
}

/// What `report` gives of `net`'s `layer` (testing.py's `layer_of`).
fn layer_of<'a>(report: &'a ElectromigrationReport, net: &str, layer: &str) -> &'a LayerCurrent {
    let found = (report.nets.iter())
        .find(|n| n.net == net)
        .unwrap_or_else(|| panic!("no net {net}"));
    (found.layers.iter())
        .find(|m| m.layer == layer)
        .unwrap_or_else(|| panic!("no layer {layer} of {net}"))
}

/// Whether `a` is `b` to `places` decimal places, as `assertAlmostEqual`
/// holds it.
fn almost(a: f64, b: f64, places: i32) -> bool {
    (a - b).abs() < 0.5 * 10f64.powi(-places)
}

/// The judge's summary of `report` (electromigration_reading.rs), as
/// report.py gave it.
fn summary_of(report: &ElectromigrationReport) -> String {
    electromigration_reading::summary(report)
}

/// The problems of what enters diffusion, a tap or poly that no contact
/// joins to metal, of what enters `cell`'s regions (measure_test.py's
/// `_contactless`).
fn contactless(cell: &Sketch, found: Entering) -> Vec<String> {
    let (_, problems) = measured_at("loose", cell, &[found]);
    (problems.into_iter())
        .filter(|p| p.ends_with("which no contact joins to metal"))
        .collect()
}

/// A loop of a 0.3 um m1 path and a 0.8 um m2 path, which a via1 joins at
/// either end: at the high resistances, the vias' rise most and push the
/// current into the m1 path, whose worst the report names high; the m2
/// path's is at the typical ones; the contact, in series with both, carries
/// the same at every set, which names typical
/// (`test_the_worst_set_of_resistances`).
#[test]
fn the_worst_set_of_resistances() {
    let mut cell = Sketch::default();
    let region = looped(&mut cell, 300, 800, "m2");
    let (report, problems) = measured_at("sets", &cell, &[held_at("on", TT, &[(region, MA)])]);
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    assert_eq!(m1.worst.resistances, "high");
    assert_eq!(m1.worst.width_um, 0.3);
    assert!(m1.worst.value_ma * 0.3 > 0.75, "{}", m1.worst.value_ma);
    assert_eq!(layer_of(&report, "a", "m2").worst.resistances, "typical");
    let contact = layer_of(&report, "a", "contact");
    assert_eq!(contact.worst.resistances, "typical");
    assert!(
        almost(contact.worst.value_ma, 1.0, 7),
        "{}",
        contact.worst.value_ma
    );
}

/// Wire by wire, the worst of every state at every condition, named with
/// both: a's m1 at the typical corner and the nominal supply in one state,
/// b's at the fast corner and the highest supply in another; c's, alike
/// everywhere, as a resistor's current is at every corner, names the first
/// state at the typical corner (`test_the_worst_of_every_state_and_condition`).
#[test]
fn the_worst_of_every_state_and_condition() {
    let mut cell = Sketch::default();
    let mut regions = HashMap::new();
    for (k, net) in ["a", "b", "c"].into_iter().enumerate() {
        let y = 5000 * k as i64;
        regions.insert(net, cell.diffusion(net, centered(1000, y + 200, 360, 360)));
        cell.add("m1", rect(0, y, 10000, y + 400), net);
        cell.pin(net, "m1", rect(9600, y, 10000, y + 400));
    }
    let (a, b, c) = (regions["a"], regions["b"], regions["c"]);
    let states = [
        held_at("idle", TT, &[(a, MA), (b, 0.1 * MA), (c, 0.2 * MA)]),
        held_at("loaded", TT, &[(a, 0.5 * MA), (b, 0.2 * MA), (c, 0.2 * MA)]),
        held_at("idle", FF, &[(a, 0.8 * MA), (b, 0.1 * MA), (c, 0.2 * MA)]),
        held_at("loaded", FF, &[(a, 0.4 * MA), (b, 0.3 * MA), (c, 0.2 * MA)]),
    ];
    let (report, problems) = measured_at("conditions", &cell, &states);
    assert!(problems.is_empty(), "{problems:?}");
    // The report's DC states, each once in the order first given, are the
    // report's writer's, measure.py's, held there (measure_test.py's
    // `test_the_states_and_activities_by_their_first_entries`).
    for (net, state, condition, amperes) in [
        ("a", "idle", TT, 1.0),
        ("b", "loaded", FF, 0.3),
        ("c", "idle", TT, 0.2),
    ] {
        let worst = &layer_of(&report, net, "m1").worst;
        assert_eq!(
            (worst.state.as_str(), worst.condition.as_str()),
            (state, condition),
            "{net}"
        );
        assert!(
            almost(worst.value_ma, amperes / 0.4, 3),
            "{net}: {}",
            worst.value_ma
        );
        let contact = &layer_of(&report, net, "contact").worst;
        assert_eq!(
            (contact.state.as_str(), contact.condition.as_str()),
            (state, condition),
            "{net}"
        );
        let carried = report.nets.iter().find(|n| n.net == net).unwrap().amperes;
        assert!(almost(carried / MA, amperes, 7), "{net}: {carried}");
    }
    let summary = summary_of(&report);
    assert!(
        summary.contains(&format!("; loaded at {FF}, typical resistances")),
        "{summary}"
    );
}

/// Two contacts on a's metal, which no pin leads out of: what enters one
/// leaves through the other ("no pin"); the currents into it balance within
/// 0.1 % of their sizes at each state, held to that state's own, or the
/// test fails (`test_a_piece_of_metal_without_a_pin`).
#[test]
fn a_piece_of_metal_without_a_pin() {
    let mut cell = Sketch::default();
    let first = cell.diffusion("a", rect(0, 0, 400, 400));
    let second = cell.diffusion("a", rect(19600, 0, 20000, 400));
    cell.add("m1", rect(0, 0, 20000, 400), "a");
    let (report, problems) = measured_at(
        "pinless",
        &cell,
        &[
            held_at("on", TT, &[(first, MA), (second, -MA)]),
            held_at("near", TT, &[(first, MA), (second, -0.9995 * MA)]),
        ],
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    assert!(almost(m1.worst.value_ma, 2.5, 3), "{}", m1.worst.value_ma);
    assert_eq!(
        m1.worst.exit,
        "no pin, so what enters it leaves through its other terminals"
    );
    let (_, problems) = measured_at(
        "pinless",
        &cell,
        &[
            held_at("off", TT, &[(first, MA), (second, -0.99 * MA)]),
            held_at("big", TT, &[(first, 10.0 * MA), (second, -10.0 * MA)]),
            held_at("small", TT, &[(first, 1e-6), (second, -0.99e-6)]),
        ],
    );
    assert_eq!(
        problems,
        [
            format!("off at {TT}: 10 uA enters a piece of a's metal that no pin leads out of"),
            format!("small at {TT}: 0.01 uA enters a piece of a's metal that no pin leads out of"),
        ]
    );
}

/// What the floor left out is tolerated on a piece by the piece's share of
/// each region, and at each time on its own: the left piece of `split`,
/// which no pin leads out of, takes half of the diffusion's 2.2 pA and
/// 2.6 pA, 1.1 pA and 1.3 pA, beside half of the 0.8 pA and 0.4 pA left out
/// of it, 0.4 pA and 0.2 pA, so that 1.1 pA could be 0.7 pA with every
/// current and balances, and 1.3 pA couldn't be under 1.1 pA and fails; at
/// two DC states, and at two times of a period
/// (`test_what_the_floor_left_out_of_a_piece_by_its_share`).
#[test]
fn what_the_floor_left_out_of_a_piece_by_its_share() {
    let mut cell = Sketch::default();
    let region = split(&mut cell);
    let (into, out) = ([2.2e-12, 2.6e-12], [8e-13, 4e-13]);
    let left = |entering: Entering, left_out: Vec<f64>| Entering {
        gross: entering.amperes.iter().cloned().collect(),
        left_out: [(region, left_out)].into_iter().collect(),
        ..entering
    };
    let states: Vec<Entering> = [("early", 0), ("late", 1)]
        .into_iter()
        .map(|(name, k)| left(held_at(name, TT, &[(region, into[k])]), vec![out[k]]))
        .collect();
    let (_, problems) = measured_at("split", &cell, &states);
    assert_eq!(
        problems,
        [format!(
            "late at {TT}: 1.3e-06 uA enters a piece of a's metal that no pin leads out of"
        )]
    );
    let times = [0.0, 1e-9];
    let cycling = left(
        over_at("cycling", TT, &times, &[(region, into.to_vec())]),
        out.to_vec(),
    );
    let (_, problems) = measured_at("split", &cell, &[cycling]);
    assert_eq!(
        problems,
        [format!(
            "cycling at {TT}: 1.3e-06 uA enters a piece of a's metal that no pin leads out \
             of, at its worst time"
        )]
    );
    // The first sample alone, at each time of a period, balances.
    let alone = left(
        over_at("cycling", TT, &times, &[(region, vec![into[0]; 2])]),
        vec![out[0]; 2],
    );
    let (_, problems) = measured_at("split", &cell, &[alone]);
    assert!(problems.is_empty(), "{problems:?}");
}

/// A net that carries less than 1 pA, leakage, isn't reported
/// (`test_what_isnt_reported`).
#[test]
fn what_isn_t_reported() {
    let mut cell = Sketch::default();
    let region = cell.diffusion("a", rect(0, 0, 400, 400));
    cell.add("m1", rect(0, 0, 5000, 400), "a");
    cell.pin("a", "m1", rect(4600, 0, 5000, 400));
    let (report, _) = measured_at("leaky", &cell, &[held_at("on", TT, &[(region, 5e-13)])]);
    assert!(report.nets.is_empty());
    let (report, _) = measured_at("leaky", &cell, &[held_at("on", TT, &[(region, 5e-12)])]);
    assert_eq!(
        report
            .nets
            .iter()
            .map(|n| n.net.as_str())
            .collect::<Vec<_>>(),
        ["a"]
    );
}

/// A 0.3 um rail that ten 0.4 um stubs feed, 0.15 mA each, and that turns
/// up at its end to a pin: from its second stub on, the rail is over its
/// limit, but for the cross-sections across a stub's end and the rail,
/// 2.3 um long, and so is the arm that turns up; they are two wires, the
/// rail and the arm, however many shapes their cross-sections cross
/// (`test_a_rail_is_one_wire`).
#[test]
fn a_rail_is_one_wire() {
    let mut cell = Sketch::default();
    cell.add("m1", rect(0, 0, 22000, 300), "a");
    cell.add("m1", rect(21700, 0, 22000, 10000), "a");
    cell.pin("a", "m1", rect(21700, 9000, 22000, 10000));
    let mut regions = Vec::new();
    for x in (1000..21000).step_by(2000) {
        cell.add("m1", rect(x, -2000, x + 400, 300), "a");
        regions.push(cell.diffusion("a", centered(x + 200, -1700, 360, 360)));
    }
    let on: Vec<(i64, f64)> = regions.iter().map(|&r| (r, 0.15 * MA)).collect();
    let (report, problems) = measured_at("rail", &cell, &[held_at("on", TT, &on)]);
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    // The rail's worst is across it, at its middle's height; the arm's
    // across the arm, at its middle's place along x.
    let mut across: Vec<(bool, bool)> = (m1.over.iter())
        .map(|w| (w.x_um == 21.85, w.y_um == 0.15))
        .collect();
    across.sort();
    assert_eq!(across, [(false, true), (true, false)]);
    assert!(
        almost(m1.worst.value_ma, 1.5 / 0.3, 3),
        "{}",
        m1.worst.value_ma
    );
    let summary = summary_of(&report);
    for words in [
        "m1: ",
        "; 2 wires over the limit",
        "2 wires and 0 cuts over their limits",
    ] {
        assert!(summary.contains(words), "{words}: {summary}");
    }
}

/// Two via1s, left and right, and two via2s, below and above, alternate
/// corner to corner on an m2 pad, as at the preamplifier's vss landing on
/// gf180mcuD: the current crosses the pad from each via1 to the via2s,
/// half of the 0.1 mA that the rail below brings across the 0.8 um pad at
/// the via2s' sides, at every size of the mesh. A cut joins only the cells
/// under it, as its edges are grid lines, so no cell that straddles two
/// cuts' corners joins them past the pad
/// (`test_cuts_that_meet_at_a_corner_on_a_pad`).
#[test]
fn cuts_that_meet_at_a_corner_on_a_pad() {
    let mut cell = Sketch::default();
    let region = cell.diffusion("a", centered(-4000, 400, 360, 360));
    cell.add("m1", rect(-4500, 150, 1020, 650), "a");
    cell.add("m2", rect(0, 0, 1020, 800), "a");
    for x in [120, 640] {
        cell.add("via1", rect(x, 270, x + 260, 530), "a");
    }
    for y in [10, 530] {
        cell.add("via2", rect(380, y, 640, y + 260), "a");
    }
    cell.add("m3", rect(370, -50, 650, 10000), "a");
    cell.pin("a", "m3", rect(370, 9000, 650, 10000));
    for size in [1.0, 0.5] {
        let (report, problems) = report_of(
            "landing",
            &cell,
            &[held_at("on", TT, &[(region, 0.1 * MA)])],
            size,
        );
        assert!(problems.is_empty(), "{size}: {problems:?}");
        let m2 = &layer_of(&report, "a", "m2").worst;
        assert!(
            almost(m2.value_ma, 0.05 / 0.8, 9),
            "{size}: {}",
            m2.value_ma
        );
        assert_eq!(m2.width_um, 0.8, "{size}");
    }
}

/// The wire of testing.py's `wired`: 20 um of 0.4 um m1 of net a to its pin,
/// fed at region 0.
fn wire() -> Sketch {
    Sketch::wired(
        &[rect(0, 0, 400, 400), rect(0, 0, 20000, 400)],
        &[rect(19000, 0, 20000, 400)],
    )
}

/// Two regions with the same waveform both contribute to what the net
/// carries, and equal periods at later conditions keep the first one's
/// name on the worst wire and contact
/// (`test_repeated_currents_keep_the_total_and_first_condition`).
#[test]
fn repeated_currents_keep_the_total_and_first_condition() {
    let mut cell = Sketch::default();
    let regions: Vec<i64> = [1000, 3000]
        .into_iter()
        .map(|x| cell.diffusion("a", centered(x, 200, 360, 360)))
        .collect();
    cell.add("m1", rect(0, 0, 10000, 400), "a");
    cell.pin("a", "m1", rect(9600, 0, 10000, 400));
    let times = [0.0, 0.25, 0.75, 1.0];
    let into: Vec<f64> = [0.0, 0.8, 0.8, 0.0].iter().map(|v| v * MA).collect();
    let amperes: Vec<(i64, Vec<f64>)> = regions.iter().map(|&r| (r, into.clone())).collect();
    let states = [
        over_at("first", TT, &times, &amperes),
        over_at("second", FF, &times, &amperes),
    ];
    let (report, problems) = measured_at("repeated", &cell, &states);
    assert!(problems.is_empty(), "{problems:?}");
    // The activities in the order first given are measure.py's, held there
    // (measure_test.py's `test_the_states_and_activities_by_their_first_entries`).
    assert_eq!(report.nets.len(), 1);
    assert!(
        almost(report.nets[0].amperes / MA, 1.2, 7),
        "{}",
        report.nets[0].amperes
    );
    for (layer, expected) in [("m1", 3.0), ("contact", 0.6)] {
        let worst = &layer_of(&report, "a", layer).worst;
        assert_eq!(
            (worst.state.as_str(), worst.condition.as_str()),
            ("first", TT),
            "{layer}"
        );
        assert!(
            almost(worst.value_ma, expected, 6),
            "{layer}: {}",
            worst.value_ma
        );
    }
}

/// Three activities through one wire, each with its own times and
/// currents, measured together, each in turn carrying the most: the worst
/// names it, at what it gives alone, so that each activity's figures are
/// its own (`test_several_activities_each_its_own`).
#[test]
fn several_activities_each_its_own() {
    let cell = wire();
    let steps = [("first", 5usize), ("second", 7), ("third", 4)];
    for (largest, _) in steps {
        let states: Vec<Entering> = (steps.iter().enumerate())
            .map(|(k, &(name, count))| {
                // NumPy's `linspace(0.0, 1.0, count)`.
                let times: Vec<f64> = (0..count).map(|i| i as f64 / (count - 1) as f64).collect();
                let peak = if name == largest {
                    3.0
                } else {
                    1.0 + k as f64 / 2.0
                };
                let into: Vec<f64> = (times.iter())
                    .map(|t| peak * MA * (std::f64::consts::PI * t).sin())
                    .collect();
                over_at(name, TT, &times, &[(0, into)])
            })
            .collect();
        let (report, problems) = measured_at("wire", &cell, &states);
        assert!(problems.is_empty(), "{largest}: {problems:?}");
        let worst = &layer_of(&report, "a", "m1").worst;
        let alone = states.iter().find(|s| s.state == largest).unwrap().clone();
        let (alone, _) = measured_at("wire", &cell, &[alone]);
        assert_eq!(worst.state, largest);
        assert!(
            almost(
                worst.value_ma,
                layer_of(&alone, "a", "m1").worst.value_ma,
                12
            ),
            "{largest}"
        );
        // Of the activity's own samples: the wire carries all that enters
        // it, one way, held by its time average, linear between samples,
        // over its 0.4 um width, in mA per um.
        let largest_state = states.iter().find(|s| s.state == largest).unwrap();
        let times = largest_state.times.as_deref().unwrap();
        let into = &largest_state.amperes[0].1;
        let carried: f64 = (times.windows(2).zip(into.windows(2)))
            .map(|(t, i)| (t[1] - t[0]) * (i[0] + i[1]) / 2.0)
            .sum();
        let expected = carried / (times[times.len() - 1] - times[0]) / MA / 0.4;
        assert_eq!(worst.figure, "average", "{largest}");
        assert!(
            almost(worst.value_ma, expected, 9),
            "{largest}: {} against {expected}",
            worst.value_ma
        );
    }
}

/// On gf180mcuD, 0.9 mA in for 0.4 of the period and 0.45 mA out for as
/// long, through a 0.4 um wire to its pin: held to the bidirectional limit,
/// 1.0 mA per um, by its average in the direction with the higher peak,
/// 0.36 mA, 0.9 mA per um, rather than to the steady limit, 0.67, by its
/// time average, 0.18 mA, 0.45 mA per um; and its contact alike, against
/// 0.28 mA a cut (`test_a_wire_whose_current_reverses`).
#[test]
fn a_wire_whose_current_reverses() {
    let times = [0.0, 0.1, 0.4, 0.5, 0.6, 0.9, 1.0];
    let into: Vec<f64> = [0.0, 0.9, 0.9, 0.0, -0.45, -0.45, 0.0]
        .iter()
        .map(|v| v * MA)
        .collect();
    let (report, problems) = measured_at(
        "wire",
        &wire(),
        &[over_at("cycling", TT, &times, &[(0, into)])],
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(report.nets.len(), 1);
    // What it carries, on average over the period, either way.
    assert!(
        almost(report.nets[0].amperes / MA, 0.54, 7),
        "{}",
        report.nets[0].amperes
    );
    let m1 = &layer_of(&report, "a", "m1").worst;
    assert_eq!((m1.figure.as_str(), m1.limit_ma), ("bidirectional", 1.0));
    assert!(almost(m1.value_ma, 0.9, 6), "{}", m1.value_ma);
    assert!(almost(m1.ratio, 0.9, 6), "{}", m1.ratio);
    let contact = &layer_of(&report, "a", "contact").worst;
    assert_eq!(
        (contact.figure.as_str(), contact.limit_ma),
        ("bidirectional", 0.28)
    );
    assert!(almost(contact.value_ma, 0.36, 6), "{}", contact.value_ma);
    let summary = summary_of(&report);
    assert!(
        summary.contains(
            "0.9 mA per um averaged over the direction with the higher peak, m1 0.4 um wide"
        ),
        "{summary}"
    );
}

/// On gf180mcuD, 1 mA in for half the period and 0.1 mA out for the other
/// half, through the 0.4 um wire: its time average, 0.45 mA, 1.12 mA per
/// um, 1.68 of the steady limit, binds, where the manual's rule for a
/// current that reverses, its average in the direction with the higher
/// peak, 0.5 mA, 1.25 mA per um, against the bidirectional limit, would
/// hold it to 1.25 of that: the check holds a current to both, stricter by
/// up to the two limits' ratio, 1.5; the period's figures, its time
/// average's size, its average over the direction with the higher peak, its
/// larger direction's and its RMS
/// (`test_a_current_mostly_one_way_is_held_by_its_average`).
#[test]
fn a_current_mostly_one_way_is_held_by_its_average() {
    let times = [0.0, 0.5, 0.5, 1.0];
    let into: Vec<f64> = [1.0, 1.0, -0.1, -0.1].iter().map(|v| v * MA).collect();
    let (report, problems) = measured_at(
        "wire",
        &wire(),
        &[over_at("pulsed", TT, &times, &[(0, into.clone())])],
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    assert_eq!(
        (m1.worst.figure.as_str(), m1.worst.limit_ma),
        ("average", 0.67)
    );
    assert!(almost(m1.worst.value_ma, 1.125, 6), "{}", m1.worst.value_ma);
    assert!(
        almost(m1.worst.ratio, 1.125 / 0.67, 6),
        "{}",
        m1.worst.ratio
    );
    assert_eq!(m1.over.len(), 1);
    let response = [1.0];
    let found = crate::figures::over_periods(
        worst::Matrix {
            values: &response,
            rows: 1,
            columns: 1,
        },
        &[crate::figures::Period {
            w: worst::Matrix {
                values: &into,
                rows: 1,
                columns: into.len(),
            },
            times: &times,
        }],
    );
    // To NumPy's `assert_allclose`, 1e-7 of each figure.
    let expected = [0.45, 0.5, 0.5, 0.505f64.sqrt()];
    assert_eq!(found[0].len(), expected.len());
    for (figure, expected) in found[0].iter().zip(expected) {
        assert!(
            (figure / MA - expected).abs() <= 1e-7 * expected,
            "{figure} {expected}"
        );
    }
}

/// Over an activity, what enters diffusion that no contact joins to metal,
/// and what enters a piece of metal that no pin leads out of, balance at
/// each time of the period, not on average: a current in and out again
/// within the period fails, named at its worst time
/// (`test_currents_that_dont_balance_at_some_time`).
#[test]
fn currents_that_don_t_balance_at_some_time() {
    let mut cell = wire();
    let loose = cell.add("diff", rect(0, 5000, 400, 5400), "b");
    let times = [0.0, 0.25, 0.5, 0.75, 1.0];
    let swing: Vec<f64> = [0.0, 1.0, 0.0, -1.0, 0.0].iter().map(|v| v * MA).collect();
    let (_, problems) = measured_at(
        "wire",
        &cell,
        &[over_at(
            "swinging",
            TT,
            &times,
            &[(0, swing.clone()), (loose, swing.clone())],
        )],
    );
    assert_eq!(
        problems,
        [format!(
            "swinging at {TT}: 1000 uA enters b's diff at (0, 5)-(0.4, 5.4) um, which no \
             contact joins to metal"
        )]
    );
    let (_, problems) = measured_at(
        "wire",
        &cell.without_pins("a"),
        &[over_at("swinging", TT, &times, &[(0, swing)])],
    );
    assert_eq!(
        problems,
        [format!(
            "swinging at {TT}: 1000 uA enters a piece of a's metal that no pin leads out of, \
             at its worst time"
        )]
    );
}

/// The wire without its pin, beside diffusion of net b that no contact
/// joins (measure_test.py's `PartsTest`): the wire's region 0, the loose
/// diffusion's its own.
fn loose() -> (Sketch, i64) {
    let mut cell = Sketch::wired(&[rect(0, 0, 400, 400), rect(0, 0, 5000, 400)], &[]);
    let loose = cell.add("diff", rect(0, 5000, 400, 5400), "b");
    (cell, loose)
}

/// What enters diffusion that no contact joins to metal fails unless it
/// adds up to nothing, as series devices' currents into the diffusion
/// between them do; contacted diffusion carries it away
/// (`test_current_into_diffusion_that_no_contact_joins`).
#[test]
fn current_into_diffusion_that_no_contact_joins() {
    let (cell, loose) = loose();
    let found = held_at("on", TT, &[(0, MA), (loose, MA)]);
    assert_eq!(
        contactless(&cell, found),
        [format!(
            "on at {TT}: 1000 uA enters b's diff at (0, 5)-(0.4, 5.4) um, which no contact \
             joins to metal"
        )]
    );
    let series = Entering {
        gross: [(0, vec![MA]), (loose, vec![2.0 * MA])]
            .into_iter()
            .collect(),
        ..held_at("on", TT, &[(0, MA), (loose, 0.0)])
    };
    assert!(contactless(&cell, series).is_empty());
}

/// A current into diffusion that no contact joins, constant over an
/// activity's period of no time, is one value, as NumPy broadcasts it
/// against the others, and fails as it would at a DC state
/// (`test_a_constant_current_over_a_period_of_no_time`).
#[test]
fn a_constant_current_over_a_period_of_no_time() {
    let mut cell = Sketch::default();
    cell.add("diff", rect(0, 5000, 400, 5400), "b");
    let found = Entering {
        times: Some(Vec::new()),
        ..held_at("on", TT, &[(0, MA)])
    };
    assert_eq!(
        contactless(&cell, found),
        [format!(
            "on at {TT}: 1000 uA enters b's diff at (0, 5)-(0.4, 5.4) um, which no contact \
             joins to metal"
        )]
    );
}

/// Diffusion that no contact joins to metal, where a device lets in 1.2 pA
/// and a passive that the floor left out would let out 0.4 pA, balances,
/// at a DC state and at each time of a period; at 5 pA, more than the
/// passive could explain, it fails; each time beside its own
/// (`test_what_the_floor_leaves_out_of_diffusion_that_no_contact_joins`).
#[test]
fn what_the_floor_leaves_out_of_diffusion_that_no_contact_joins() {
    let (cell, loose) = loose();
    // `amperes` into the loose diffusion, beside the 0.4 pA left out, at a
    // DC state, or at each time of `period`.
    let entering = |amperes: &[f64], out: &[f64], period: Option<&[f64]>| Entering {
        state: "on".to_string(),
        condition: TT.to_string(),
        times: period.map(<[f64]>::to_vec),
        amperes: vec![(0, vec![MA]), (loose, amperes.to_vec())],
        gross: [(0, vec![MA]), (loose, amperes.to_vec())]
            .into_iter()
            .collect(),
        left_out: [(loose, out.to_vec())].into_iter().collect(),
    };
    let refused = |amperes: &str| {
        vec![format!(
            "on at {TT}: {amperes} uA enters b's diff at (0, 5)-(0.4, 5.4) um, which no \
             contact joins to metal"
        )]
    };
    let period = [0.0, 1.0];
    for times in [None, Some(&period[..])] {
        let n = times.map_or(1, <[f64]>::len);
        assert!(
            contactless(&cell, entering(&vec![1.2e-12; n], &vec![4e-13; n], times)).is_empty(),
            "{times:?}"
        );
        assert_eq!(
            contactless(&cell, entering(&vec![5e-12; n], &vec![4e-13; n], times)),
            refused("5e-06"),
            "{times:?}"
        );
    }
    // Each time beside its own: 1.1 pA beside 0.4 pA balances, 1.3 pA
    // beside 0.2 pA doesn't, as it would beside the period's 0.4 pA.
    let into = [1.1e-12, 1.3e-12];
    assert_eq!(
        contactless(&cell, entering(&into, &[4e-13, 2e-13], Some(&period))),
        refused("1.3e-06")
    );
    // The first sample alone, at each time of a period, balances.
    assert!(contactless(&cell, entering(&[into[0]; 2], &[4e-13; 2], Some(&period))).is_empty());
}

/// A run of poly 0.18 um wide, the one link from a piece of net a's metal
/// without a pin, where 1 mA enters at a diffusion contact, to one with a
/// pin: of its metal alone, without the poly meshed, the piece has no way
/// out (poly_test.py's `test_poly_that_joins_two_pieces_of_metal`, whose
/// poly the poly checks' crate holds, poly_tests.rs).
#[test]
fn metal_that_poly_alone_joins_has_no_way_out() {
    let mut cell = Sketch::default();
    // poly_test.py's `_jumper`: the run, with a contact and an m1 pad over
    // each end.
    cell.add("poly", rect(0, 0, 10000, 180), "a");
    for x in [0, 9600] {
        let pad = rect(x, 0, x + 400, 400);
        cell.add("poly", pad, "a");
        cell.add("contact", centered(pad.cx(), pad.cy(), 220, 220), "a");
        cell.add("m1", pad, "a");
    }
    let region = cell.diffusion("a", rect(-2000, 0, -1000, 1000));
    cell.add("m1", rect(-2000, 0, 400, 1000), "a");
    cell.add("m1", rect(9600, 0, 12000, 1000), "a");
    cell.pin("a", "m1", rect(11000, 0, 12000, 1000));
    let (_, unmeshed) = measured_at("jumper", &cell, &[held_at("midway", TT, &[(region, MA)])]);
    assert_eq!(unmeshed.len(), 1, "{unmeshed:?}");
    assert!(unmeshed[0].contains("no pin leads out of"), "{unmeshed:?}");
}

// What solving_test.py held solving.py's `Feeds`, `components`, `exits`
// and `factor` to, and network_test.py's two cases of flows, through the
// extension, which went with solving.py (proposals/done/layout_in_rust.md, step
// 16j): the crate's own, each cut's and cross-section's current read as the
// check reads it (`Solved::currents`).

use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

#[path = "lu_references.rs"]
mod lu_references;
use lu_references::{
    CHAIN_SCIPY, GRID_3_CONDUCTANCES, GRID_3_CURRENTS, GRID_3_SCIPY, GRID_8_CONDUCTANCES,
    GRID_8_CURRENTS, GRID_8_SCIPY, GRID_CONDUCTANCES, GRID_EXACT, GRID_SCIPY, NEGATIVE_SCIPY,
};

/// The piece of `network` that holds `node`: its nodes, and which of the
/// network's it marks.
fn piece_of(network: &Network, node: i64) -> (Vec<usize>, Vec<bool>) {
    let component = (components(network).into_iter())
        .find(|c| c.contains(&(node as usize)))
        .expect("the node's piece");
    let mut member = vec![false; network.nodes];
    for &n in &component {
        member[n] = true;
    }
    (component, member)
}

/// The piece of `network` that holds `exit`, with its nodes at 0 V, at
/// gf180mcuD's `resistances`.
fn solved_at(network: &Network, resistances: Resistances, exit: &Exit) -> Solved {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let g = conductances(network, &tech, resistances, None).expect("the conductances");
    let (component, member) = piece_of(network, exit.nodes[0]);
    let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
    Solved::of(network, &component, &member, &grounded, &g).expect("solved")
}

/// The current through each cut, from below, and each cross-section,
/// across its line, in amperes, of `into` entering their regions,
/// (region, amperes) each, and leaving at `exit`, at `resistances`, as the
/// check reads them (testing.py's `flows`, which gave every edge's).
fn flowing(
    network: &Network,
    resistances: Resistances,
    into: &[(i64, f64)],
    exit: &Exit,
) -> (Vec<f64>, Vec<f64>) {
    let solved = solved_at(network, resistances, exit);
    let feeds = Feeds::of(network);
    let amperes = |region: i64| (into.iter().find(|(r, _)| *r == region)).map_or(0.0, |(_, a)| *a);
    let entering: Vec<Vec<f64>> = (feeds.shares.iter())
        .map(|row| {
            let shares = row.iter().zip(&feeds.regions);
            vec![shares.map(|(s, &r)| s * amperes(r)).sum::<f64>()]
        })
        .collect();
    let (cuts, sections, _, _) = solved
        .currents(&feeds.nodes, &entering)
        .expect("the currents");
    let first = |rows: Vec<Vec<f64>>| rows.into_iter().map(|r| r[0]).collect();
    (first(cuts), first(sections))
}

/// testing.py's `pin_exit`: the one pin's exit whose name holds `which`.
fn pin_exit(network: &Network, which: &str) -> Exit {
    let [pin] = &network.pins[..] else {
        panic!("{} pins, not one", network.pins.len());
    };
    (pin.iter().find(|e| e.name.contains(which)))
        .expect("the exit")
        .clone()
}

/// `layer`'s cross-sections and their figures, in mA per um, of their
/// `currents` in amperes.
fn per_um<'a>(network: &'a Network, currents: &[f64], layer: &str) -> Vec<(&'a Section, f64)> {
    (network.sections.iter().zip(currents))
        .filter(|(s, _)| s.layer == layer)
        .map(|(s, &i)| (s, i.abs() * 1e6 / s.length()))
        .collect()
}

/// The worst of `figures`.
fn worst_of(figures: &[(&Section, f64)]) -> f64 {
    figures
        .iter()
        .map(|f| f.1)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// testing.py's `cut_currents`: the currents of `layer`'s cuts, in mA,
/// largest first.
fn cut_ma(network: &Network, cuts: &[f64], layer: &str) -> Vec<f64> {
    let mut found: Vec<f64> = (network.cuts.iter().zip(cuts))
        .filter(|(c, _)| c.layer == layer)
        .map(|(_, i)| i.abs() / MA)
        .collect();
    found.sort_by(|a, b| b.total_cmp(a));
    found
}

/// Whether `found` is `expected` within `atol` and `rtol` of its size, as
/// NumPy's `assert_allclose` holds it.
fn close(found: f64, expected: f64, rtol: f64, atol: f64) -> bool {
    (found - expected).abs() <= atol + rtol * expected.abs()
}

/// Whether `section` crosses `axis` in the open span from `low` to `high`.
fn along(section: &Section, axis: Axis, low: f64, high: f64) -> bool {
    matches!(section.span, Span::Axis { axis: a, at, .. } if a == axis && low < at && at < high)
}

/// `at` turned a quarter, about the origin.
fn turned(at: Rect) -> Rect {
    rect(-at.y1, at.x0, -at.y0, at.x1)
}

/// 1 mA into a contact at one end of a 0.4 um wire, out at a pin at the
/// other: every cross-section across it carries 1 mA, 2.5 mA per um; past
/// the pin, nothing; a contact's cut carries all of it
/// (`test_a_straight_wire_carries_its_current_over_its_width`).
#[test]
fn a_straight_wire_carries_its_current_over_its_width() {
    let cell = Sketch::wired(
        &[rect(0, 0, 400, 400), rect(0, 0, 20000, 400)],
        &[rect(19000, 0, 20000, 400)],
    )
    .cell();
    let network = network_of(&cell, "a");
    let exit = pin_exit(&network, "middle");
    let (cuts, sections) = flowing(&network, Resistances::Typical, &[(0, MA)], &exit);
    let [contact] = &network.cuts[..] else {
        panic!("one cut");
    };
    assert_eq!(
        (
            contact.below.as_str(),
            contact.implant.as_str(),
            contact.shapes.len()
        ),
        ("diff", "nplus", 1)
    );
    assert!(almost(cut_ma(&network, &cuts, "contact")[0], 1.0, 7));
    let figures = per_um(&network, &sections, "m1");
    let across: Vec<(&Section, f64, f64)> = figures
        .iter()
        .filter_map(|&(s, fig)| match s.span {
            Span::Axis {
                axis: Axis::X, at, ..
            } => Some((s, at, fig)),
            _ => None,
        })
        .collect();
    for &(section, at, figure) in &across {
        assert_eq!(section.length(), 400.0);
        if (400.0..=19000.0).contains(&at) {
            assert!(almost(figure, 2.5, 6), "{at}: {figure}");
        } else {
            assert!(figure <= 2.5 + 1e-9, "{at}: {figure}");
        }
    }
    assert!(almost(worst_of(&figures), 2.5, 6));
    let &(middle, _, _) = (across.iter())
        .find(|&&(s, _, _)| along(s, Axis::X, 9000.0, 11000.0))
        .expect("a cross-section at the middle");
    let drawn = Drawn::of(&network, &cell, &[]);
    assert_eq!(drawn.crossed(middle), [rect(0, 0, 20000, 400)]);
}

/// Currents into a net that repeat an earlier column are solved once, and
/// each maps to its column; two that differ by one unit in the last place
/// keep a column each (`test_each_distinct_injection_is_solved_once`).
#[test]
fn each_distinct_injection_is_solved_once() {
    let cell = Sketch::wired(
        &[rect(0, 0, 400, 400), rect(0, 0, 20000, 400)],
        &[rect(19000, 0, 20000, 400)],
    )
    .cell();
    let network = network_of(&cell, "a");
    assert_eq!(components(&network).len(), 1);
    let solved = solved_at(
        &network,
        Resistances::Typical,
        &pin_exit(&network, "middle"),
    );
    let feeds = Feeds::of(&network);
    assert_eq!(feeds.regions, [0]);
    let up = MA.next_up();
    let amperes = [MA, up, MA, 2.0 * MA, up];
    let entering: Vec<Vec<f64>> = (feeds.shares.iter())
        .map(|row| amperes.iter().map(|a| row[0] * a).collect())
        .collect();
    let (cuts, sections, kept, inverse) =
        solved.currents(&feeds.nodes, &entering).expect("currents");
    assert_eq!(kept, [0, 1, 3]);
    assert_eq!(inverse, [0, 1, 0, 2, 1]);
    assert_eq!(
        (cuts.len(), sections.len()),
        (network.cuts.len(), network.sections.len())
    );
    assert!(sections.iter().chain(&cuts).all(|row| row.len() == 3));
    // A column each of the three, solved: the potentials' own columns, as
    // base counted them; the two a unit in the last place apart may solve
    // to the same bits.
    let potentials = solved
        .potentials(&feeds.nodes, &entering)
        .expect("potentials");
    assert!(potentials.size > 0);
    assert_eq!(potentials.right.len(), 3 * potentials.size);
    for row in sections.iter().chain(&cuts) {
        assert!(close(row[2], 2.0 * row[0], 1e-12, 0.0), "{row:?}");
    }
}

/// The currents through the cuts and the cross-sections that the check
/// reads from the nodes' potentials are those that every edge's current
/// gives them, within rounding (1e-12 of the 1 mA, where a cross-section
/// carries next to nothing), on a loop of m1 and m2 joined by via1s, at
/// each set of resistances and at each exit
/// (`test_the_readout_gives_each_edges_current`).
#[test]
fn the_readout_gives_each_edge_s_current() {
    let mut sketch = Sketch::default();
    let region = looped(&mut sketch, 300, 800, "m2");
    let network = network_of(&sketch.cell(), "a");
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let feeds = Feeds::of(&network);
    let column = (feeds.regions.iter().position(|&r| r == region)).expect("the region's column");
    let pieces: Vec<Vec<usize>> = (components(&network).into_iter())
        .filter(|c| c.len() > 1)
        .collect();
    let [component] = &pieces[..] else {
        panic!("one piece of more than one node");
    };
    let mut member = vec![false; network.nodes];
    for &n in component {
        member[n] = true;
    }
    // What enters each node, shared by the region's contacts by their cuts
    // (testing.py's `injection`).
    let mut injection = vec![0.0; network.nodes];
    for (_, contacts) in network.contacts.iter().filter(|(r, _)| *r == region) {
        let cuts: f64 = contacts.iter().map(|(_, c)| as_float(*c)).sum();
        for (node, c) in contacts {
            injection[*node as usize] += MA * as_float(*c) / cuts;
        }
    }
    let every: Vec<i64> = (0..network.nodes as i64).collect();
    let into_every: Vec<Vec<f64>> = injection.iter().map(|&v| vec![v]).collect();
    let into_feeds: Vec<Vec<f64>> = (feeds.shares.iter())
        .map(|row| vec![row[column] * MA])
        .collect();
    let count = network.cuts.len();
    for (resistances, named) in RESISTANCES {
        let g = conductances(&network, &tech, resistances, None).expect("conductances");
        for exit in exits(&network, &member).expect("the exits") {
            let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
            let solved = Solved::of(&network, component, &member, &grounded, &g).expect("solved");
            // Each edge's current, from a to b, of its conductance and its
            // ends' potentials, the edges of the piece's alone.
            let found = solved.potentials(&every, &into_every).expect("potentials");
            let volts = |n: usize| solved.potential(&found, n, 0);
            let edges: Vec<f64> = (0..network.a.len())
                .map(|e| {
                    let (a, b) = (network.a[e] as usize, network.b[e] as usize);
                    if member[a] {
                        g[e] * (volts(a) - volts(b))
                    } else {
                        0.0
                    }
                })
                .collect();
            // Each cross-section's, of its faces' (testing.py's `through`).
            let mut through = vec![0.0; network.sections.len()];
            for (&row, &face) in network.rows.iter().zip(&network.columns) {
                through[row as usize] += edges[count + face as usize];
            }
            let (cuts, sections, _, _) = solved
                .currents(&feeds.nodes, &into_feeds)
                .expect("currents");
            let at = format!("{named}, {}", exit.name);
            // A row each, of one column, before their figures.
            assert_eq!((cuts.len(), sections.len()), (count, through.len()), "{at}");
            assert!(
                cuts.iter().chain(&sections).all(|row| row.len() == 1),
                "{at}"
            );
            for (k, (read, edge)) in cuts.iter().zip(&edges[..count]).enumerate() {
                assert!(
                    close(read[0], *edge, 1e-12, 1e-12 * MA),
                    "{at}: cut {k}, {} against {edge}",
                    read[0]
                );
            }
            for (k, (read, sum)) in sections.iter().zip(&through).enumerate() {
                assert!(
                    close(read[0], *sum, 1e-12, 1e-12 * MA),
                    "{at}: cross-section {k}, {} against {sum}",
                    read[0]
                );
            }
            assert!(sections.iter().any(|s| s[0].abs() > 0.1 * MA), "{at}");
        }
    }
}

/// An L of a 0.4 um arm and a 0.8 um one carries each arm's current over
/// its width, 2.5 and 1.25 mA per um, and no more at its corner; a T, the
/// current from its stem out at both ends of its bar, half of it along
/// each arm (`test_an_l_bend_and_a_t_junction_carry_their_arms_current`).
#[test]
fn an_l_bend_and_a_t_junction_carry_their_arms_current() {
    let cell = Sketch::wired(
        &[rect(0, 0, 10000, 400), rect(9200, 0, 10000, 10000)],
        &[rect(9200, 9000, 10000, 10000)],
    )
    .cell();
    let network = network_of(&cell, "a");
    let exit = pin_exit(&network, "middle");
    let (_, sections) = flowing(&network, Resistances::Typical, &[(0, MA)], &exit);
    let figures = per_um(&network, &sections, "m1");
    let most = |keep: &dyn Fn(&Section) -> bool| {
        (figures.iter().filter(|(s, _)| keep(s)))
            .map(|f| f.1)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    assert!(almost(
        most(&|s: &Section| matches!(s.span, Span::Axis { axis: Axis::X, at, .. } if at < 9200.0)),
        2.5,
        6
    ));
    assert!(almost(
        most(&|s: &Section| along(s, Axis::Y, 400.0, 9000.0)),
        1.25,
        6
    ));
    assert!(almost(worst_of(&figures), 2.5, 6));

    let cell = Sketch::wired(
        &[rect(4800, 400, 5200, 10000), rect(0, 0, 10000, 400)],
        &[rect(0, 0, 400, 400), rect(9600, 0, 10000, 400)],
    )
    .cell();
    let network = network_of(&cell, "a");
    let pieces: Vec<Vec<usize>> = (components(&network).into_iter())
        .filter(|c| c.len() > 1)
        .collect();
    let [component] = &pieces[..] else {
        panic!("one piece of more than one node");
    };
    let (_, member) = piece_of(&network, component[0] as i64);
    let joined = exits(&network, &member).expect("the exits").remove(0);
    assert_eq!(joined.name, "every pin joined, at its middle");
    let (_, sections) = flowing(&network, Resistances::Typical, &[(0, MA)], &joined);
    let figures = per_um(&network, &sections, "m1");
    let stem: Vec<f64> = (figures.iter())
        .filter(|(s, _)| along(s, Axis::Y, 1000.0, 5000.0))
        .map(|f| f.1)
        .collect();
    let arms: Vec<f64> = (figures.iter())
        .filter(|(s, _)| along(s, Axis::X, 600.0, 4400.0) || along(s, Axis::X, 5600.0, 9400.0))
        .map(|f| f.1)
        .collect();
    assert!(!stem.is_empty() && !arms.is_empty());
    for figure in stem {
        assert!(almost(figure, 2.5, 6), "{figure}");
    }
    for figure in arms {
        assert!(almost(figure, 1.25, 6), "{figure}");
    }
}

/// Two 0.28 um strips that overlap offset across, neither covering the
/// other: where they overlap the metal is 0.38 um wide and carries the
/// current over that, not each strip as a parallel wire
/// (`test_offset_overlaps_count_once`).
#[test]
fn offset_overlaps_count_once() {
    let cell = Sketch::wired(
        &[
            rect(0, 0, 2000, 280),
            rect(0, 0, 10000, 280),
            rect(5000, 100, 15000, 380),
        ],
        &[rect(14600, 100, 15000, 380)],
    )
    .cell();
    let network = network_of(&cell, "a");
    let exit = pin_exit(&network, "middle");
    let (_, sections) = flowing(&network, Resistances::Typical, &[(0, MA)], &exit);
    let figures = per_um(&network, &sections, "m1");
    let overlap: Vec<&(&Section, f64)> = (figures.iter())
        .filter(|(s, _)| along(s, Axis::X, 5000.0, 10000.0))
        .collect();
    assert!(!overlap.is_empty());
    for (section, figure) in overlap {
        assert_eq!(section.length(), 380.0);
        assert!(almost(*figure, 1.0 / 0.38, 6), "{figure}");
    }
    assert!(almost(worst_of(&figures), 1.0 / 0.28, 6));
}

/// Two paths between pads, 0.3 and 0.8 um wide, carry their shares of the
/// current by their widths, 0.3 / 1.1 and 0.8 / 1.1, within the pads'
/// spreading: their cells are shaped unlike (0.15 um and 0.2 um across), so
/// that only each face's shared edge over the distance between its cells'
/// centres, not its inverse, splits it so
/// (`test_a_loop_splits_its_current_by_its_paths_widths`).
#[test]
fn a_loop_splits_its_current_by_its_paths_widths() {
    let mut sketch = Sketch::default();
    let region = looped(&mut sketch, 300, 800, "m1");
    let network = network_of(&sketch.cell(), "a");
    let exit = pin_exit(&network, "middle");
    let (_, sections) = flowing(&network, Resistances::Typical, &[(region, MA)], &exit);
    // Each path's current, in mA, by its cross-section's span, the last
    // of those across it near the middle, as the Python's dict kept it.
    let mut middle: Vec<((f64, f64), f64)> = Vec::new();
    for (s, f) in per_um(&network, &sections, "m1") {
        if let Span::Axis {
            axis: Axis::X,
            at,
            low,
            high,
        } = s.span
            && 11800.0 < at
            && at < 12200.0
        {
            let (span, carried) = ((low, high), f * (high - low) / 1000.0);
            match middle.iter_mut().find(|(at, _)| *at == span) {
                Some((_, value)) => *value = carried,
                None => middle.push((span, carried)),
            }
        }
    }
    middle.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
    let spans: Vec<(f64, f64)> = middle.iter().map(|m| m.0).collect();
    assert_eq!(spans, [(0.0, 800.0), (1600.0, 1900.0)]);
    let (wide, narrow) = (middle[0].1, middle[1].1);
    assert!((narrow - 0.3 / 1.1).abs() <= 0.01, "{narrow}");
    assert!(almost(wide + narrow, 1.0, 7), "{}", wide + narrow);
}

/// An L, a T's bar and an offset overlap, turned a quarter: the same
/// cross-sections, the same figures (`test_the_same_turned_a_quarter`).
#[test]
fn the_same_turned_a_quarter() {
    let rects = [
        rect(0, 0, 10000, 400),
        rect(9200, 0, 10000, 10000),
        rect(3000, 300, 7000, 900),
        rect(9100, 5000, 9900, 6000),
    ];
    let pins = [rect(9200, 9000, 10000, 10000)];
    let found: Vec<Vec<(f64, f64)>> = [false, true]
        .iter()
        .map(|&turn| {
            let (rects, pins): (Vec<Rect>, Vec<Rect>) = if turn {
                (
                    rects.iter().map(|&r| turned(r)).collect(),
                    pins.iter().map(|&r| turned(r)).collect(),
                )
            } else {
                (rects.to_vec(), pins.to_vec())
            };
            let network = network_of(&Sketch::wired(&rects, &pins).cell(), "a");
            let exit = pin_exit(&network, "middle");
            let (_, sections) = flowing(&network, Resistances::Typical, &[(0, MA)], &exit);
            let mut figures: Vec<(f64, f64)> = (per_um(&network, &sections, "m1").into_iter())
                .map(|(s, f)| (python_round(s.length(), 3), python_round(f, 6)))
                .collect();
            figures.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            figures
        })
        .collect();
    assert!(!found[0].is_empty());
    assert_eq!(found[0], found[1]);
}

/// Python's `round` of a float to `places` decimals: the nearest multiple
/// of 10^-places to the double's exact value, of a tie the even one, read
/// back as the nearest double.
fn python_round(value: f64, places: u32) -> f64 {
    let scale = BigRational::from_integer(num_bigint::BigInt::from(10u32).pow(places));
    let scaled = BigRational::from_float(value).expect("a finite figure") * &scale;
    let floor = scaled.floor();
    let rest = &scaled - &floor;
    let half = BigRational::new(1.into(), 2.into());
    let odd = !(floor.to_integer() % num_bigint::BigInt::from(2)).is_zero();
    let nearest = if rest > half || (rest == half && odd) {
        floor + BigRational::one()
    } else {
        floor
    };
    (nearest / scale).to_f64().expect("a double")
}

/// Python's `round` of ties to the even, where rounding away from nought
/// differs (commit 3ff74820d), and of the rest to the nearest.
#[test]
fn python_s_round() {
    assert_eq!(python_round(0.0625, 3), 0.062);
    assert_eq!(python_round(0.0635, 3), 0.064);
    assert_eq!(python_round(2.5, 0), 2.0);
    assert_eq!(python_round(-2.5, 0), -2.0);
    assert_eq!(python_round(1.0 / 0.38, 6), 2.631579);
    assert_eq!(python_round(400.0, 3), 400.0);
}

/// Each pin alone, at its middle and at either end, and with two, every pin
/// joined at its middle: out at the far pin alone, the bottom bar carries
/// all of it; with both joined, less than half
/// (`test_where_the_current_leaves`).
#[test]
fn where_the_current_leaves() {
    let mut sketch = Sketch::default();
    let region = sketch.diffusion("a", rect(0, 0, 1000, 1000));
    sketch.add("m1", rect(0, 0, 1000, 20000), "a");
    sketch.add("m1", rect(1000, 0, 30000, 1000), "a");
    sketch.add("m1", rect(29000, 0, 30000, 20000), "a");
    sketch.pin("a", "m1", rect(0, 10000, 1000, 20000));
    sketch.pin("a", "m1", rect(29000, 10000, 30000, 20000));
    let network = network_of(&sketch.cell(), "a");
    let pieces: Vec<Vec<usize>> = (components(&network).into_iter())
        .filter(|c| c.len() > 1)
        .collect();
    let [component] = &pieces[..] else {
        panic!("one piece of more than one node");
    };
    let (_, member) = piece_of(&network, component[0] as i64);
    let leaving = exits(&network, &member).expect("the exits");
    let names: Vec<&str> = leaving.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "every pin joined, at its middle",
            "pin m1 (0, 10)-(1, 20) um alone, at its middle",
            "pin m1 (0, 10)-(1, 20) um alone, at its lower end",
            "pin m1 (0, 10)-(1, 20) um alone, at its upper end",
            "pin m1 (29, 10)-(30, 20) um alone, at its middle",
            "pin m1 (29, 10)-(30, 20) um alone, at its lower end",
            "pin m1 (29, 10)-(30, 20) um alone, at its upper end",
        ]
    );
    let bar = |exit: &Exit| {
        let (_, sections) = flowing(&network, Resistances::Typical, &[(region, MA)], exit);
        (per_um(&network, &sections, "m1").into_iter())
            .filter(|(s, _)| along(s, Axis::X, 2000.0, 28000.0))
            .map(|f| f.1)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    assert!(almost(bar(&leaving[4]), 1.0, 6), "{}", bar(&leaving[4]));
    assert!(bar(&leaving[0]) < 0.5, "{}", bar(&leaving[0]));
}

/// Four via1s where a pad meets a strap, an array no longer than they are
/// wide, are one resistor whose cuts share its current, which carries all
/// of it (network_test.py's `test_a_compact_array_shares_its_current`,
/// whose array's count, resistance and share stay its own).
#[test]
fn a_compact_array_carries_its_current() {
    let mut sketch = Sketch::default();
    let region = sketch.diffusion("a", rect(0, 0, 2000, 2000));
    sketch.add("m1", rect(0, 0, 2000, 2000), "a");
    sketch.add("m2", rect(0, 0, 2000, 20000), "a");
    for x in [500, 1020] {
        for y in [500, 1020] {
            sketch.add("via1", rect(x, y, x + 260, y + 260), "a");
        }
    }
    sketch.pin("a", "m2", rect(0, 18000, 2000, 20000));
    let network = network_of(&sketch.cell(), "a");
    let arrays: Vec<&crate::Cut> = network.cuts.iter().filter(|c| c.layer == "via1").collect();
    let [array] = &arrays[..] else {
        panic!("one array of via1s");
    };
    assert_eq!(array.shapes.len(), 4);
    let exit = pin_exit(&network, "middle");
    let (cuts, _) = flowing(&network, Resistances::Typical, &[(region, MA)], &exit);
    let found = cut_ma(&network, &cuts, "via1");
    assert_eq!(found.len(), 1);
    assert!((found[0] - 1.0).abs() < 5e-10, "{found:?}");
}

/// A finger's row of contacts, each its own: the diffusion joins nothing,
/// so each carries its share of what enters it, equally
/// (network_test.py's `test_a_diffusions_contacts_share_its_current`, whose
/// contacts' count, implant and resistance stay its own).
#[test]
fn a_diffusion_s_contacts_share_its_current() {
    let mut sketch = Sketch::default();
    let region = sketch.add("diff", rect(0, 0, 500, 4000), "s");
    sketch.add("pplus", rect(-200, -200, 700, 4200), "");
    for y in (200..3800).step_by(900) {
        sketch.add("contact", rect(140, y, 360, y + 220), "s");
    }
    sketch.add("m1", rect(100, 0, 400, 4000), "s");
    sketch.pin("s", "m1", rect(100, 3600, 400, 4000));
    let network = network_of(&sketch.cell(), "s");
    let exit = pin_exit(&network, "upper");
    let (cuts, _) = flowing(&network, Resistances::Typical, &[(region, MA)], &exit);
    let found = cut_ma(&network, &cuts, "contact");
    assert_eq!(found.len(), 4);
    for share in found {
        assert!((share - 0.25).abs() < 5e-13, "{share}");
    }
}

/// solving_test.py's `_network`: a network of `nodes` joined by `edges`,
/// the first `cuts` of them cuts of via1 and the others faces of m1.
fn few(nodes: usize, edges: &[(i64, i64)], cuts: usize) -> Network {
    let faces = edges.len() - cuts;
    Network {
        net: "a".to_string(),
        nodes,
        a: edges.iter().map(|e| e.0).collect(),
        b: edges.iter().map(|e| e.1).collect(),
        cuts: (0..cuts)
            .map(|_| crate::Cut {
                layer: "via1".to_string(),
                below: "m1".to_string(),
                implant: String::new(),
                x_nm: 0.0,
                y_nm: 0.0,
                shapes: vec![0],
            })
            .collect(),
        layers: vec!["m1".to_string()],
        face_layer: vec![0; faces],
        face_factor: vec![1.0; faces],
        ..Default::default()
    }
}

/// `few`'s network with a cross-section of a face each, `faces`.
fn crossed_at(mut network: Network, faces: &[i64]) -> Network {
    network.sections = (faces.iter())
        .map(|_| Section {
            layer: "m1".to_string(),
            span: Span::Axis {
                axis: Axis::X,
                at: 0.0,
                low: 0.0,
                high: 1000.0,
            },
        })
        .collect();
    network.rows = (0..faces.len() as i64).collect();
    network.columns = faces.to_vec();
    network
}

/// A region's current shared by its contacts' cuts, 3 and 1, and a node
/// that two regions' contacts share: what enters each node, by the
/// regions' shares, is what their cuts share of it
/// (`test_where_each_regions_current_enters`; its reference,
/// testing.py's `injection`, went with it).
#[test]
fn where_each_region_s_current_enters() {
    let network = Network {
        contacts: vec![
            (7, vec![(0, Amount::Float(3.0)), (2, Amount::Float(1.0))]),
            (9, vec![(2, Amount::Float(2.0))]),
        ],
        ..few(3, &[(0, 1)], 0)
    };
    let feeds = Feeds::of(&network);
    assert_eq!((feeds.nodes, feeds.regions), (vec![0, 2], vec![7, 9]));
    assert_eq!(feeds.shares, [[0.75, 0.0], [0.25, 1.0]]);
    // 4 A into 7 and 1 A into 9: 3 A into node 0, and 1 A and 1 A into 2.
    let into: Vec<f64> = (feeds.shares.iter())
        .map(|row| row[0] * 4.0 + row[1])
        .collect();
    assert_eq!(into, [3.0, 2.0]);
}

/// A network's pieces, each its nodes ascending, in the order of their
/// least (`test_the_pieces_of_a_network`).
#[test]
fn the_pieces_of_a_network() {
    let found = components(&few(5, &[(0, 1), (3, 2)], 0));
    assert_eq!(found, [vec![0, 1], vec![2, 3], vec![4]]);
}

/// solving_test.py's `_pin`: a pin's exits, at its middle and either end.
fn pin_of(name: &str, middle: i64, first: i64, second: i64) -> [Exit; 3] {
    let exit = |node: i64, at: &str| Exit {
        nodes: vec![node],
        name: format!("{name} alone, at its {at}"),
    };
    [
        exit(middle, "middle"),
        exit(first, "left end"),
        exit(second, "right end"),
    ]
}

/// Every pin on the piece joined at its middle, where it has two or more,
/// then each alone at its middle and either end, each at its own node; a
/// pin on another piece is that piece's; and an end on another piece than
/// its pin's middle fails (`test_where_the_current_leaves_a_piece`).
#[test]
fn where_the_current_leaves_a_piece_of_a_few_nodes() {
    let network = Network {
        pins: vec![
            pin_of("A", 0, 0, 1),
            pin_of("B", 1, 1, 1),
            pin_of("C", 2, 2, 3),
        ],
        ..few(4, &[(0, 1), (2, 3)], 0)
    };
    let found = exits(&network, &[true, true, false, false]).expect("the exits");
    let found: Vec<(Vec<i64>, &str)> = (found.iter())
        .map(|e| (e.nodes.clone(), e.name.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (vec![0, 1], "every pin joined, at its middle"),
            (vec![0], "A alone, at its middle"),
            (vec![0], "A alone, at its left end"),
            (vec![1], "A alone, at its right end"),
            (vec![1], "B alone, at its middle"),
            (vec![1], "B alone, at its left end"),
            (vec![1], "B alone, at its right end"),
        ]
    );
    let other = exits(&network, &[false, false, true, true]).expect("the exits");
    assert_eq!(other[0].name, "C alone, at its middle");
    let broken = Network {
        pins: vec![pin_of("D", 0, 0, 2)],
        ..few(4, &[(0, 1), (2, 3)], 0)
    };
    assert_eq!(
        exits(&broken, &[true, true, false, false]),
        Err(Raised::Electromigration(
            "a: its D alone, at its right end isn't on the piece of its metal that the pin's middle \
             is on"
                .to_string()
        ))
    );
}

/// A chain of 1 S and 2 S from node 0 to node 2, at 0 V, its second edge a
/// cut: what enters node 0 flows through both, what enters node 1 through
/// the second alone, which a cross-section across the first reads; an
/// injection that another repeats, or that differs only at the exit, is
/// solved once; and the edges of another piece carry nothing
/// (`test_each_edges_current_with_the_exit_at_0_v`).
#[test]
fn each_edge_s_current_with_the_exit_at_0_v() {
    let network = crossed_at(few(5, &[(1, 2), (0, 1), (3, 4)], 1), &[0, 1]);
    let member = [true, true, true, false, false];
    let solved = Solved::of(&network, &[0, 1, 2], &member, &[2], &[2.0, 1.0, 1.0]).expect("solved");
    let entering = vec![
        vec![1.0, 0.0, 1.0],
        vec![0.0, 1.0, 0.0],
        vec![0.0, 0.0, 5.0],
    ];
    let (cuts, sections, kept, inverse) = solved.currents(&[0, 1, 2], &entering).expect("currents");
    assert_eq!((kept, inverse), (vec![0, 1], vec![0, 1, 0]));
    let near = |found: &[Vec<f64>], expected: &[[f64; 2]]| {
        found.len() == expected.len()
            && (found.iter().zip(expected)).all(|(f, e)| {
                f.len() == 2 && close(f[0], e[0], 1e-7, 0.0) && close(f[1], e[1], 1e-7, 0.0)
            })
    };
    assert!(near(&cuts, &[[1.0, 1.0]]), "{cuts:?}");
    assert!(near(&sections, &[[1.0, 0.0], [0.0, 0.0]]), "{sections:?}");
    let found = solved.potentials(&[0], &[vec![1.0]]).expect("potentials");
    let volts = [
        solved.potential(&found, 0, 0),
        solved.potential(&found, 1, 0),
    ];
    assert!(
        close(volts[0], 1.5, 1e-7, 0.0) && close(volts[1], 0.5, 1e-7, 0.0),
        "{volts:?}"
    );
}

/// The solve's refusals in the Python's words, which the check's program
/// and the poly checks' binding give (`solve::python`): a piece joined to
/// the node at 0 V only by an edge of 0 S, as SciPy's singular factor was,
/// naming a node of it, not a matrix's row; an island; a NaN conductance,
/// naming its edge; and a network too large to hold
/// (`test_the_solve_s_refusals_are_the_python_s`).
#[test]
fn the_solve_s_refusals_in_the_python_s_words() {
    let words = |found: Result<Solved, solve::Error>| -> (&'static str, String) {
        solve::python(&found.err().expect("refused"))
    };
    let zero = few(3, &[(0, 1), (1, 2)], 0);
    let (class, said) = words(Solved::of(&zero, &[0, 1, 2], &[true; 3], &[0], &[0.0, 0.5]));
    assert_eq!(class, "RuntimeError");
    assert!(
        said.starts_with("Factor is exactly singular: ") && said.contains(" holds node 1 "),
        "{said}"
    );
    let island = few(4, &[(0, 1), (2, 3)], 0);
    let (class, said) = words(Solved::of(
        &island,
        &[0, 1, 2, 3],
        &[true; 4],
        &[0],
        &[1.0, 1.0],
    ));
    assert_eq!(class, "RuntimeError");
    assert!(said.contains(" holds node 2 "), "{said}");
    let (class, said) = words(Solved::of(
        &zero,
        &[0, 1, 2],
        &[true; 3],
        &[0],
        &[f64::NAN, 0.5],
    ));
    assert_eq!(class, "RuntimeError");
    assert!(said.contains("edge 0's conductance"), "{said}");
    let too_large = solve::factor(1 << 62, &[0], &[1], &[0, 1], &[0], &[1.0]);
    assert_eq!(
        solve::python(&too_large.err().expect("refused")).0,
        "MemoryError"
    );
}

/// The edges of a grid of `side` by `side` nodes, its rows' first, then its
/// columns'.
fn grid(side: i64) -> Vec<(i64, i64)> {
    let across =
        (0..side).flat_map(|r| (0..side - 1).map(move |c| (r * side + c, r * side + c + 1)));
    let down =
        (0..side - 1).flat_map(|r| (0..side).map(move |c| (r * side + c, (r + 1) * side + c)));
    across.chain(down).collect()
}

/// The exact potentials of nodes 1 on, node 0 at 0 V, for an ampere into
/// each in turn, a column each, by Gaussian elimination in rationals, of
/// each conductance's exact value.
fn exact_potentials(nodes: usize, edges: &[(i64, i64)], g: &[f64]) -> Vec<Vec<BigRational>> {
    let size = nodes - 1;
    let zero = BigRational::zero();
    let mut rows = vec![vec![zero.clone(); 2 * size]; size];
    for (&(a, b), &conductance) in edges.iter().zip(g) {
        let g = BigRational::from_float(conductance).expect("a finite conductance");
        for (i, j) in [(a as usize, b as usize), (b as usize, a as usize)] {
            if i > 0 {
                rows[i - 1][i - 1] += &g;
                if j > 0 {
                    rows[i - 1][j - 1] -= &g;
                }
            }
        }
    }
    for (k, row) in rows.iter_mut().enumerate() {
        row[size + k] = BigRational::one();
    }
    for k in 0..size {
        let pivot = (k..size).find(|&r| !rows[r][k].is_zero()).expect("a pivot");
        rows.swap(k, pivot);
        let head = rows[k].clone();
        for (r, row) in rows.iter_mut().enumerate() {
            if r != k && !row[k].is_zero() {
                let ratio = &row[k] / &head[k];
                for (x, y) in row.iter_mut().zip(&head) {
                    *x -= &ratio * y;
                }
            }
        }
    }
    (0..size)
        .map(|column| {
            (0..size)
                .map(|r| &rows[r][size + column] / &rows[r][r])
                .collect()
        })
        .collect()
}

/// The potentials of nodes 1 on that the crate solves, node 0 at 0 V, for
/// an ampere into each in turn, a column each; and the solve.
fn solved_potentials(nodes: usize, edges: &[(i64, i64)], g: &[f64]) -> (Vec<Vec<f64>>, Solved) {
    let network = few(nodes, edges, 0);
    let every: Vec<usize> = (0..nodes).collect();
    let solved = Solved::of(&network, &every, &vec![true; nodes], &[0], g).expect("solved");
    let into: Vec<i64> = (1..nodes as i64).collect();
    let eye: Vec<Vec<f64>> = (1..nodes)
        .map(|r| (1..nodes).map(|c| if r == c { 1.0 } else { 0.0 }).collect())
        .collect();
    let found = solved.potentials(&into, &eye).expect("potentials");
    let columns = (0..nodes - 1)
        .map(|c| (1..nodes).map(|n| solved.potential(&found, n, c)).collect())
        .collect();
    (columns, solved)
}

/// The largest size of `values`, NaN where any is, as NumPy's `max` of
/// their sizes gives it.
fn largest_of<'a>(values: impl IntoIterator<Item = &'a f64>) -> f64 {
    values.into_iter().fold(0.0f64, |m, v| {
        if v.is_nan() || m.is_nan() {
            f64::NAN
        } else {
            m.max(v.abs())
        }
    })
}

/// The test of base's solving_test.py: `head` within 1e-7 of `largest`,
/// the largest of SciPy's solution, of SciPy's `base`, or no farther from
/// `exact` than SciPy's is, each distance exact; a figure that isn't
/// finite, neither.
fn as_base_held(head: f64, base: f64, exact: &BigRational, largest: f64) -> bool {
    if !head.is_finite() {
        return false;
    }
    let distance = |v: f64| (BigRational::from_float(v).expect("finite") - exact).abs();
    (head - base).abs() <= 1e-7 * largest || distance(head) <= distance(base)
}

/// Each of `found`'s figures, a column each, held as base held it, to
/// `base`'s, SciPy's, of `largest`, and `exact`'s, and within 1e-7 of
/// `exact_largest`, the largest of the exact solution's, where `near`.
fn held_as_base(
    name: &str,
    found: &[Vec<f64>],
    base: &[Vec<f64>],
    exact: &[Vec<BigRational>],
    (largest, exact_largest): (f64, Option<f64>),
) {
    assert_eq!(found.len(), base.len(), "{name}");
    assert_eq!(found.len(), exact.len(), "{name}");
    for (c, ((head, base), truth)) in found.iter().zip(base).zip(exact).enumerate() {
        assert_eq!(
            (head.len(), base.len()),
            (truth.len(), truth.len()),
            "{name}"
        );
        for (r, ((h, b), t)) in head.iter().zip(base).zip(truth).enumerate() {
            assert!(
                as_base_held(*h, *b, t, largest),
                "{name}: row {r}, column {c}: {h} against SciPy's {b}"
            );
            if let Some(exact_largest) = exact_largest {
                let t = t.to_f64().expect("a double");
                assert!(
                    (h - t).abs() <= 1e-7 * exact_largest,
                    "{name}: row {r}, column {c}: {h} against {t}"
                );
            }
        }
    }
}

/// `values`, each a double's exact rational.
fn exactly(values: &[Vec<f64>]) -> Vec<Vec<BigRational>> {
    (values.iter())
        .map(|c| {
            (c.iter())
                .map(|v| BigRational::from_float(*v).expect("finite"))
                .collect()
        })
        .collect()
}

/// `rows`, a row each, as vectors.
fn rows_of<const N: usize>(rows: &[[f64; N]]) -> Vec<Vec<f64>> {
    rows.iter().map(|r| r.to_vec()).collect()
}

/// Matrices that a Cholesky refuses and SciPy's LU solved: a negative
/// conductance, and a grid of 24 decades, its conductances drawn as base's
/// test drew them. Each potential is within 1e-7 of the largest of SciPy's
/// solution of SciPy's, or no farther from the exact one than SciPy's is,
/// as base held it; and within 1e-7 of the largest of the exact
/// solution's: the negative conductance's computed here, the grid's by
/// `fractions` (lu_references.rs), as this test can't in its time, each
/// rounded to a double (`test_what_base_solved_the_lu_solves`; its chain is
/// `an_alternating_chain_as_base_solved_it`). The exact bound alone would
/// pass node 4's potential, of an ampere into node 4, 0.19 V off at
/// 138282.34 V, though farther than SciPy's from both (commit 3ff74820d).
#[test]
fn what_base_solved_the_lu_solves() {
    let edges = [(0, 1), (1, 2), (2, 3), (1, 3)];
    let g = [1.0, 2.0, 3.0, -0.5];
    let (found, _) = solved_potentials(4, &edges, &g);
    let exact = exact_potentials(4, &edges, &g);
    let rounded: Vec<Vec<f64>> = (exact.iter())
        .map(|c| c.iter().map(|v| v.to_f64().expect("a double")).collect())
        .collect();
    let base = rows_of(&NEGATIVE_SCIPY);
    let largest = (
        largest_of(base.iter().flatten()),
        Some(largest_of(rounded.iter().flatten())),
    );
    held_as_base("a negative conductance", &found, &base, &exact, largest);
    let (found, _) = solved_potentials(25, &grid(5), &GRID_CONDUCTANCES);
    let (base, rounded) = (rows_of(&GRID_SCIPY), rows_of(&GRID_EXACT));
    let largest = (
        largest_of(base.iter().flatten()),
        Some(largest_of(rounded.iter().flatten())),
    );
    let exact = exactly(&rounded);
    held_as_base("a grid of 24 decades", &found, &base, &exact, largest);
    // The figure that the exact bound alone passes and base's test refuses.
    let (truth, scipy) = (GRID_EXACT[3][3], GRID_SCIPY[3][3]);
    assert!((truth - 138282.53237231297).abs() < 1e-9, "{truth}");
    let off = 138282.34;
    assert!((off - truth).abs() <= 1e-7 * largest.1.expect("the exact largest"));
    assert!(!as_base_held(off, scipy, &exact[3][3], largest.0));
}

/// A chain of conductances alternating 1e-12 and 1e12 S, which SciPy's LU
/// solved far from the exact potentials, as the crate's does: each
/// potential is within 1e-7 of the largest of SciPy's solution
/// (lu_references.rs), or no farther from the exact one than SciPy's is
/// (`test_what_base_solved_the_lu_solves`'s chain, held as it held it).
#[test]
fn an_alternating_chain_as_base_solved_it() {
    let edges: Vec<(i64, i64)> = (0..12).map(|k| (k, k + 1)).collect();
    let g: Vec<f64> = (0..12)
        .map(|k| if k % 2 == 1 { 1e12 } else { 1e-12 })
        .collect();
    let (found, _) = solved_potentials(13, &edges, &g);
    let base = rows_of(&CHAIN_SCIPY);
    let largest = (largest_of(base.iter().flatten()), None);
    held_as_base(
        "an alternating chain",
        &found,
        &base,
        &exact_potentials(13, &edges, &g),
        largest,
    );
}

/// On grids whose conductances span 3 decades, as buck_stage's meshes'
/// span 757 to 1, and 8, drawn as base's test drew them, each edge's
/// current for an ampere into each node, read as the check reads it, is
/// within 1e-7 of the largest of its column of SciPy's of SciPy's, or no
/// farther from the exact one than SciPy's is, as base held it; and within
/// 1e-7 of the largest of the exact column's, by `fractions`
/// (lu_references.rs), as this test can't compute them in its time
/// (`test_a_grid_s_edge_currents_within_eight_decades`).
#[test]
fn a_grid_s_edge_currents_within_eight_decades() {
    let edges = grid(5);
    let nodes = 25;
    let faces: Vec<i64> = (0..edges.len() as i64).collect();
    let network = crossed_at(few(nodes, &edges, 0), &faces);
    let every: Vec<usize> = (0..nodes).collect();
    let into: Vec<i64> = (1..nodes as i64).collect();
    let eye: Vec<Vec<f64>> = (1..nodes)
        .map(|r| (1..nodes).map(|c| if r == c { 1.0 } else { 0.0 }).collect())
        .collect();
    for (decades, g, base, exact) in [
        (3, &GRID_3_CONDUCTANCES, &GRID_3_SCIPY, &GRID_3_CURRENTS),
        (8, &GRID_8_CONDUCTANCES, &GRID_8_SCIPY, &GRID_8_CURRENTS),
    ] {
        let solved = Solved::of(&network, &every, &vec![true; nodes], &[0], g).expect("solved");
        let (_, found, _, _) = solved.currents(&into, &eye).expect("currents");
        assert_eq!(found.len(), edges.len());
        assert!(found.iter().all(|row| row.len() == nodes - 1));
        // A column each, of an ampere into each node, the crossing's sign
        // the face's, from a to b.
        let columns: Vec<Vec<f64>> = (0..nodes - 1)
            .map(|c| found.iter().map(|row| row[c]).collect())
            .collect();
        for (column, ((head, base), exact)) in columns.iter().zip(base).zip(exact).enumerate() {
            let name = format!("{decades} decades, column {column}");
            let largest = (largest_of(base), Some(largest_of(exact)));
            let exact = exactly(&[exact.to_vec()]);
            held_as_base(
                &name,
                std::slice::from_ref(head),
                &[base.to_vec()],
                &exact,
                largest,
            );
        }
    }
}

/// A chain of 20,000 edges, an ampere into its far end: each edge carries
/// it, a cross-section each, within 1e-7 A, and the far end's potential is
/// the sum of the edges' resistances (`test_a_long_chain_s_currents_are_exact`).
#[test]
fn a_long_chain_s_currents_are_exact() {
    let count = 20_000;
    let edges: Vec<(i64, i64)> = (0..count as i64).map(|k| (k, k + 1)).collect();
    let faces: Vec<i64> = (0..count as i64).collect();
    let network = crossed_at(few(count + 1, &edges, 0), &faces);
    let g: Vec<f64> = (0..count).map(|k| 1.0 + (k % 7) as f64).collect();
    let every: Vec<usize> = (0..=count).collect();
    let solved = Solved::of(&network, &every, &vec![true; count + 1], &[0], &g).expect("solved");
    let far = [count as i64];
    let (cuts, sections, _, _) = solved.currents(&far, &[vec![1.0]]).expect("currents");
    assert_eq!((cuts.len(), sections.len()), (0, count));
    // Each a row of one column, finite and within the bound, as NumPy's
    // maximum, which a NaN fails, held them (commit 3ff74820d).
    for (k, row) in sections.iter().enumerate() {
        assert_eq!(row.len(), 1, "cross-section {k}");
        assert!(
            row[0].is_finite() && (row[0].abs() - 1.0).abs() <= 1e-7,
            "cross-section {k}: {}",
            row[0]
        );
    }
    let found = solved.potentials(&far, &[vec![1.0]]).expect("potentials");
    let exact: f64 = g.iter().map(|g| 1.0 / g).sum();
    let head = solved.potential(&found, count, 0);
    assert!(
        head.is_finite() && (head - exact).abs() <= 1e-7 * exact,
        "{head} against {exact}"
    );
}

/// `crossing_product` respects negative face signs in `Network.signs`.
#[test]
fn a_signed_crossing_product_applies_negative_signs() {
    let network = Network {
        sections: vec![Section {
            layer: "m1".to_string(),
            span: Span::Diagonal {
                x0: 0,
                y0: 0,
                x1: 100,
                y1: 100,
            },
        }],
        rows: vec![0, 0],
        columns: vec![0, 1],
        signs: vec![1, -1],
        ..Default::default()
    };
    let faces = vec![vec![(0, 2.0), (1, -2.0)], vec![(1, 3.0), (2, -3.0)]];
    let found = crossing_product(&network, &faces);
    // Face 0 (+1): (0, 2), (1, -2); face 1 (-1): (1, -3), (2, 3).
    assert_eq!(found[0], vec![(2, 3.0), (1, -5.0), (0, 2.0)]);
}

/// A corner overlap in all four orientations (both falling NW->SE and rising
/// SW->NE diagonals, current entering from either wire) is measured across its
/// diagonal with the exact current density `I / hypot(w, h)`, including a
/// 1-cell overlap box, a partial corner fill, and a full L-corner fill.
#[test]
fn a_diagonal_cross_section_measures_all_four_corner_orientations() {
    let measure_m1 = |rects: &[Rect], feed: Rect, pin: Rect, layer: &str| {
        let mut cell = Sketch::default();
        let region = cell.diffusion("a", feed);
        for &r in rects {
            cell.add(layer, r, "a");
        }
        if layer == "m3" {
            cell.add("m1", feed.grown(100, 100).expect("grown"), "a");
            cell.add("m2", feed.grown(100, 100).expect("grown"), "a");
            let cut = centered(feed.cx(), feed.cy(), 260, 260);
            cell.add("via1", cut, "a");
            cell.add("via2", cut, "a");
        }
        cell.pin("a", layer, pin);
        let (report, problems) =
            report_of("corner", &cell, &[held_at("on", TT, &[(region, MA)])], 1.0);
        assert!(problems.is_empty(), "{problems:?}");
        let net = report.nets.iter().find(|n| n.net == "a").expect("net a");
        net.layers
            .iter()
            .find(|l| l.layer == layer)
            .expect("layer")
            .worst
            .clone()
    };

    let diag_300 = 0.3_f64.hypot(0.3);
    // All four 90-degree rotations/mirrors of two 1.5 um wires overlapping
    // 0.3 x 0.3 um at a corner: two falling diagonals and two rising diagonals.
    let cases = [
        // Falling (NW-out at (9.7, 1.5), SE-out at (10.0, 1.2)).
        (
            [rect(0, 0, 10000, 1500), rect(9700, 1200, 11200, 11200)],
            centered(1000, 750, 360, 360),
            rect(9700, 10200, 11200, 11200),
            (9.85, 1.35),
        ),
        // Falling, mirrored in x and y (current entering vertical wire).
        (
            [rect(0, 0, 1500, 10000), rect(1200, 9700, 11200, 11200)],
            centered(750, 1000, 360, 360),
            rect(10200, 9700, 11200, 11200),
            (1.35, 9.85),
        ),
        // Rising (SW-out at (9.7, 9.7), NE-out at (10.0, 10.0)).
        (
            [rect(0, 9700, 10000, 11200), rect(9700, 0, 11200, 10000)],
            centered(1000, 10450, 360, 360),
            rect(9700, 0, 11200, 1000),
            (9.85, 9.85),
        ),
        // Rising, mirrored (SW-out at (1.2, 1.2), NE-out at (1.5, 1.5)).
        (
            [rect(0, 1200, 1500, 11200), rect(1200, 0, 11200, 1500)],
            centered(750, 10200, 360, 360),
            rect(10200, 0, 11200, 1500),
            (1.35, 1.35),
        ),
    ];
    for (rects, feed, pin, (mx, my)) in cases {
        let worst = measure_m1(&rects, feed, pin, "m1");
        assert!(
            (worst.width_um - diag_300).abs() < 1e-9,
            "width {}: {worst:?}",
            worst.width_um
        );
        assert!(
            (worst.value_ma - 1.0 / diag_300).abs() < 1e-6,
            "value {}: {worst:?}",
            worst.value_ma
        );
        assert!(
            (worst.x_um - mx).abs() < 1e-9 && (worst.y_um - my).abs() < 1e-9,
            "mid ({}, {}) vs ({mx}, {my})",
            worst.x_um,
            worst.y_um
        );
        assert_eq!(worst.shapes.len(), 2, "{:?}", worst.shapes);
    }

    // 1-cell overlap box: 0.25 x 0.25 um overlap on m3 (min_width = 0.28 um),
    // so the entire overlap box is a single mesh cell whose center sits on the
    // diagonal.
    let diag_250 = 0.25_f64.hypot(0.25);
    let single_cell = measure_m1(
        &[rect(0, 0, 10000, 1500), rect(9750, 1250, 11250, 11250)],
        centered(1000, 750, 360, 360),
        rect(9750, 10250, 11250, 11250),
        "m3",
    );
    assert!(
        (single_cell.width_um - diag_250).abs() < 1e-9,
        "{single_cell:?}"
    );
    assert!(
        (single_cell.value_ma - 1.0 / diag_250).abs() < 1e-6,
        "{single_cell:?}"
    );

    // Partial corner fill (0.7 x 0.7 um square over the 0.3 x 0.3 um overlap)
    // widens the diagonal from 0.424 um to 0.707 um, still narrower than 1.5 um.
    let diag_500 = 0.5_f64.hypot(0.5);
    let partial = measure_m1(
        &[
            rect(0, 0, 10000, 1500),
            rect(9700, 1200, 11200, 11200),
            rect(9500, 1000, 10200, 1700),
        ],
        centered(1000, 750, 360, 360),
        rect(9700, 10200, 11200, 11200),
        "m1",
    );
    assert!((partial.width_um - diag_500).abs() < 1e-9, "{partial:?}");
    assert!(
        (partial.value_ma - 1.0 / diag_500).abs() < 1e-6,
        "{partial:?}"
    );

    // Full L-corner fill eliminates the diagonal narrowing: worst reads the
    // 1.5 um wire width.
    let full = measure_m1(
        &[
            rect(0, 0, 10000, 1500),
            rect(9700, 1200, 11200, 11200),
            rect(9700, 0, 11200, 1500),
        ],
        centered(1000, 750, 360, 360),
        rect(9700, 10200, 11200, 11200),
        "m1",
    );
    assert!((full.width_um - 1.5).abs() < 1e-9, "{full:?}");
    assert!((full.value_ma - 1.0 / 1.5).abs() < 1e-6, "{full:?}");
}

/// Exact dac_driver vss m3 geometry from the bug report: a 0.28 x 0.90 um
/// child via-enclosure shape buried inside a 0.50 x 2.50 um pin column, plus a
/// 0.38 x 0.62 um parent landing pad overlapping the column across its whole
/// height. Measures cleanly at the 0.50 um column width.
#[test]
fn a_buried_shape_under_a_pin_column_does_not_narrow_the_metal() {
    let mut cell = Sketch::default();
    let buried = rect(-218580, 1050, -218300, 1950);
    let pad = rect(-218780, 505, -218400, 1125);
    let column = rect(-218580, 0, -218080, 2500);
    let feed = centered(-218330, 2200, 260, 260);
    let region = cell.diffusion("vss", feed);
    cell.add("m1", feed.grown(100, 100).expect("grown"), "vss");
    cell.add("m2", feed.grown(100, 100).expect("grown"), "vss");
    cell.add("via1", feed, "vss");
    cell.add("via2", feed, "vss");
    cell.add("m3", buried, "vss");
    cell.add("m3", pad, "vss");
    cell.add("m3", column, "vss");
    cell.pin("vss", "m3", rect(-218580, 0, -218080, 300));
    let (report, problems) =
        report_of("dac_vss", &cell, &[held_at("on", TT, &[(region, MA)])], 1.0);
    assert!(problems.is_empty(), "{problems:?}");
    let net = report.nets.iter().find(|n| n.net == "vss").expect("vss");
    let m3 = net.layers.iter().find(|l| l.layer == "m3").expect("m3");
    assert!((m3.worst.width_um - 0.5).abs() < 1e-9, "{:?}", m3.worst);
    assert!((m3.worst.value_ma - 2.0).abs() < 1e-6, "{:?}", m3.worst);
}

/// Two 0.62 um pads sticking off opposite sides of a 0.50 um vertical rail,
/// staggered so they overlap 0.125 um in y (diagonal 0.515 um < 0.62 um):
/// current crossing from pad to pad is held at the 0.515 um diagonal, while
/// current flowing along the 0.50 um rail is held at the 0.50 um rail width.
#[test]
fn staggered_opposite_side_pads_on_a_rail_are_measured_not_refused() {
    let rail = rect(0, 0, 500, 4000);
    let left_pad = rect(-2000, 505, 0, 1125);
    let right_pad = rect(500, 1000, 2500, 1620);

    // Pad-to-pad current crosses the 0.515 um diagonal neck.
    let mut across = Sketch::default();
    let region = across.diffusion("a", centered(-1500, 815, 360, 360));
    for r in [rail, left_pad, right_pad] {
        across.add("m1", r, "a");
    }
    across.pin("a", "m1", rect(2000, 1000, 2500, 1620));
    let (report, problems) = report_of(
        "staggered_across",
        &across,
        &[held_at("on", TT, &[(region, MA)])],
        1.0,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = &report.nets[0].layers[0].worst;
    let expected_w = 0.5_f64.hypot(0.125);
    assert!((m1.width_um - expected_w).abs() < 1e-9, "{m1:?}");
    assert!((m1.value_ma - 1.0 / expected_w).abs() < 1e-6, "{m1:?}");

    // Along-rail current is held at the 0.50 um rail width (the oblique cut
    // carries the same current over a longer 0.515 um length, so lower density).
    let mut along = Sketch::default();
    let region = along.diffusion("a", centered(250, 3600, 360, 360));
    for r in [rail, left_pad, right_pad] {
        along.add("m1", r, "a");
    }
    along.pin("a", "m1", rect(0, 0, 500, 400));
    let (report, problems) = report_of(
        "staggered_along",
        &along,
        &[held_at("on", TT, &[(region, MA)])],
        1.0,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = &report.nets[0].layers[0].worst;
    assert!((m1.width_um - 0.5).abs() < 1e-9, "{m1:?}");
    assert!((m1.value_ma - 2.0).abs() < 1e-6, "{m1:?}");
}

/// A narrow corner overlap in one arm of a parallel loop converges cleanly
/// when the mesh bound is halved.
#[test]
fn a_diagonal_neck_in_a_parallel_loop_converges_on_halving() {
    let mut cell = Sketch::default();
    let region = cell.diffusion("a", centered(1000, 750, 360, 360));
    // Left bus, top arm with 0.3 x 0.3 um corner overlap, bottom straight arm,
    // right bus.
    cell.add("m1", rect(0, 0, 10000, 1500), "a");
    cell.add("m1", rect(9700, 1200, 11200, 8000), "a");
    cell.add("m1", rect(0, 0, 1500, 8000), "a");
    cell.add("m1", rect(0, 6500, 11200, 8000), "a");
    cell.pin("a", "m1", rect(9700, 6500, 11200, 8000));

    let (coarse, problems) = report_of("loop", &cell, &[held_at("on", TT, &[(region, MA)])], 1.0);
    assert!(problems.is_empty(), "{problems:?}");
    let (fine, problems) = report_of("loop", &cell, &[held_at("on", TT, &[(region, MA)])], 0.5);
    assert!(problems.is_empty(), "{problems:?}");
    let w_coarse = &coarse.nets[0].layers[0].worst;
    let w_fine = &fine.nets[0].layers[0].worst;
    let diag = 0.3_f64.hypot(0.3);
    assert!((w_coarse.width_um - diag).abs() < 1e-9, "{w_coarse:?}");
    assert!((w_fine.width_um - diag).abs() < 1e-9, "{w_fine:?}");
    let drift = (w_fine.value_ma - w_coarse.value_ma).abs() / w_fine.value_ma;
    assert!(drift < 0.03, "drift {drift}: {w_coarse:?} vs {w_fine:?}");
}

/// A stepped corner overlap (partial corner fill) groups its overlapping
/// diagonal cross-sections into one over-limit wire, and a via cut centered
/// inside a narrow corner overlap does not split its shorted cells across the
/// diagonal cut even when mesh halving subdivides the cut.
#[test]
fn stepped_corner_groups_one_wire_and_cut_in_overlap_stays_whole() {
    // Stepped corner over its limit: 1 mA across 0.707 um -> 1.414 mA/um > m1
    // limit (0.67 mA/um at 125 C), while the 1.5 um arms (0.667 mA/um) stay
    // below 0.67: all 4 overlapping diagonals collapse to 1 over entry (not 4).
    let mut stepped = Sketch::default();
    let region = stepped.diffusion("a", centered(1000, 750, 360, 360));
    stepped.add("m1", rect(0, 0, 10000, 1500), "a");
    stepped.add("m1", rect(9700, 1200, 11200, 11200), "a");
    stepped.add("m1", rect(9500, 1000, 10200, 1700), "a");
    stepped.pin("a", "m1", rect(9700, 10200, 11200, 11200));
    let (report, problems) = report_of(
        "stepped",
        &stepped,
        &[held_at("on", TT, &[(region, MA)])],
        1.0,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = &report.nets[0].layers[0];
    assert_eq!(m1.over.len(), 1, "{:?}", m1.over);
    assert!(
        (m1.over[0].width_um - 0.5_f64.hypot(0.5)).abs() < 1e-9,
        "{:?}",
        m1.over[0]
    );

    // A via1 sitting inside a 0.3 x 0.3 um corner overlap on m1 (with an m2
    // cap carrying no exit current): at both size=1.0 and size=0.5 (which
    // subdivides the 0.26 x 0.26 um via1 into 2x2 cells), the diagonal still
    // measures the full 1 mA / 0.424 um.
    let mut with_via = Sketch::default();
    let region = with_via.diffusion("a", centered(1000, 750, 360, 360));
    with_via.add("m1", rect(0, 0, 10000, 1500), "a");
    with_via.add("m1", rect(9700, 1200, 11200, 11200), "a");
    with_via.add("via1", rect(9720, 1220, 9980, 1480), "a");
    with_via.add("m2", rect(9600, 1100, 10100, 1600), "a");
    with_via.pin("a", "m1", rect(9700, 10200, 11200, 11200));
    let diag = 0.3_f64.hypot(0.3);
    for size in [1.0, 0.5] {
        let (report, problems) = report_of(
            "via_in_corner",
            &with_via,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size}: {problems:?}");
        let m1 = report.nets[0]
            .layers
            .iter()
            .find(|l| l.layer == "m1")
            .expect("m1");
        assert!(
            (m1.worst.width_um - diag).abs() < 1e-9,
            "size {size}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag).abs() < 1e-6,
            "size {size}: {:?}",
            m1.worst
        );
    }
}

/// Finding 1 regression: diagonal cuts are built against the network's final
/// electrical nodes, so pins inside the overlap, compact multi-via arrays, and
/// wide cuts extending into exterior strips all carry the full 1 mA without
/// undercounting, while genuinely unmeasurable crossings (opposite-side pins
/// collapsed onto one node, or a cut shorting all faces of a diagonal) raise
/// `Raised::Electromigration`.
#[test]
fn diagonal_cut_handles_shorted_pins_arrays_and_wide_cuts_and_refuses_unmeasurable() {
    let diag_300 = 0.3_f64.hypot(0.3);

    // 1. Pin placed entirely on the high side of a 300 x 300 nm corner overlap:
    // reads the full 1 mA across the diagonal at both default and halved meshes.
    let mut high_pin = Sketch::default();
    let region = high_pin.diffusion("a", centered(1000, 750, 360, 360));
    high_pin.add("m1", rect(0, 0, 10000, 1500), "a");
    high_pin.add("m1", rect(9700, 1200, 11200, 11200), "a");
    high_pin.pin("a", "m1", rect(9830, 1410, 9870, 1450));
    for size in [1.0, 0.5] {
        let (report, problems) = report_of(
            "high_pin",
            &high_pin,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size}: {problems:?}");
        let m1 = layer_of(&report, "a", "m1");
        assert!(
            (m1.worst.width_um - diag_300).abs() < 1e-9,
            "size {size}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag_300).abs() < 1e-6,
            "size {size}: {:?}",
            m1.worst
        );
    }

    // 2. Two-via compact array inside the overlap with an m2 cap (no upper-layer
    // exit): compact-array merging must not split cells across the staircase.
    let mut two_vias = Sketch::default();
    let region = two_vias.diffusion("a", centered(1000, 750, 360, 360));
    two_vias.add("m1", rect(0, 0, 10000, 1500), "a");
    two_vias.add("m1", rect(9700, 1200, 11200, 11200), "a");
    two_vias.add("via1", rect(9710, 1210, 9830, 1330), "a");
    two_vias.add("via1", rect(9870, 1370, 9990, 1490), "a");
    two_vias.add("m2", rect(9600, 1100, 10100, 1600), "a");
    two_vias.pin("a", "m1", rect(9700, 10200, 11200, 11200));
    for size in [1.0, 0.5] {
        let (report, problems) = report_of(
            "two_vias",
            &two_vias,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size}: {problems:?}");
        let m1 = layer_of(&report, "a", "m1");
        assert!(
            (m1.worst.width_um - diag_300).abs() < 1e-9,
            "size {size}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag_300).abs() < 1e-6,
            "size {size}: {:?}",
            m1.worst
        );
    }

    // 3. Single wide cut extending into both exterior strips (with an m2 cap
    // carrying no exit current): coboundary deformation keeps the node whole
    // and reads the full 1 mA across the diagonal.
    let mut wide_cut = Sketch::default();
    let region = wide_cut.diffusion("a", centered(1000, 750, 360, 360));
    wide_cut.add("m1", rect(0, 0, 10000, 1500), "a");
    wide_cut.add("m1", rect(9700, 1200, 11200, 11200), "a");
    wide_cut.add("via1", rect(9600, 1250, 10100, 1450), "a");
    wide_cut.add("m2", rect(9500, 1100, 10200, 1600), "a");
    wide_cut.pin("a", "m1", rect(9700, 10200, 11200, 11200));
    for size in [1.0, 0.5] {
        let (report, problems) = report_of(
            "wide_cut",
            &wide_cut,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size}: {problems:?}");
        let m1 = layer_of(&report, "a", "m1");
        assert!(
            (m1.worst.width_um - diag_300).abs() < 1e-9,
            "size {size}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag_300).abs() < 1e-6,
            "size {size}: {:?}",
            m1.worst
        );
    }

    // 4. Unmeasurable crossing: a horizontal pin whose left and right exits sit
    // on opposite sides of a 1x1 overlap cell on m3 (min_width = 280 nm) so
    // both exits collapse onto the same electrical node.
    let mut opposite_pins = Sketch::default();
    opposite_pins.add("m3", rect(0, 0, 10000, 1500), "a");
    opposite_pins.add("m3", rect(9750, 1250, 11250, 11250), "a");
    opposite_pins.pin("a", "m3", rect(9760, 1340, 9990, 1410));
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let built = crate::networks(
        &opposite_pins.cell(),
        &rules_of(&tech, &opposite_pins.cell()),
        1.0,
        3.0,
        None,
    );
    assert!(
        matches!(built, Err(Raised::Electromigration(ref msg)) if msg.contains("pin exits on opposite sides")),
        "{built:?}"
    );

    // 5. Unmeasurable crossing: a single cut covering the entire metal piece so
    // zero unshorted faces remain to separate the diagonal's sides.
    let mut all_shorted = Sketch::default();
    all_shorted.add("m1", rect(0, 0, 10000, 1500), "a");
    all_shorted.add("m1", rect(9700, 1200, 11200, 11200), "a");
    all_shorted.add("via1", rect(0, 0, 11200, 11200), "a");
    all_shorted.add("m2", rect(0, 0, 11200, 11200), "a");
    all_shorted.pin("a", "m2", rect(9700, 10200, 11200, 11200));
    let built = crate::networks(
        &all_shorted.cell(),
        &rules_of(&tech, &all_shorted.cell()),
        1.0,
        3.0,
        None,
    );
    assert!(
        matches!(built, Err(Raised::Electromigration(ref msg)) if msg.contains("no unshorted faces")),
        "{built:?}"
    );
}

/// Finding 2 regression: the orthogonal-cutset pruning keeps a diagonal
/// whenever no source-free orthogonal cutset bounds its current density.
#[test]
fn orthogonal_cutset_pruning_keeps_worst_diagonal_section() {
    // 1. Two parallel left arms (1000 nm and 410 nm) bridged by a 90 nm slit
    // into a 300 x 300 nm overlap (424 nm diagonal): the 410 nm orthogonal span
    // carries only one branch's 0.15 mA, while the 424 nm diagonal carries both
    // branches' 0.30 mA (0.707 mA/um > 0.517 mA/um).
    let mut split_arms = Sketch::default();
    let r_lo = split_arms.diffusion("a", centered(1000, 500, 360, 360));
    let r_hi = split_arms.diffusion("a", centered(1000, 1295, 360, 360));
    split_arms.add("m1", rect(0, 0, 10000, 1000), "a");
    split_arms.add("m1", rect(9710, 1000, 10000, 1090), "a");
    split_arms.add("m1", rect(0, 1090, 10000, 1500), "a");
    split_arms.add("m1", rect(9700, 1200, 11200, 11200), "a");
    split_arms.pin("a", "m1", rect(9700, 10200, 11200, 11200));
    let (report, problems) = report_of(
        "split_arms",
        &split_arms,
        &[held_at("on", TT, &[(r_lo, 0.15 * MA), (r_hi, 0.15 * MA)])],
        1.0,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    let diag = 0.3_f64.hypot(0.3);
    assert!((m1.worst.width_um - diag).abs() < 1e-9, "{:?}", m1.worst);
    assert!(
        (m1.worst.value_ma - 0.3 / diag).abs() < 1e-5,
        "{:?}",
        m1.worst
    );

    // 2. A '+' crossing of two 1 um wires with +1 mA entering from West and
    // South and -1 mA exiting to North and East: every orthogonal arm carries
    // 1.00 mA/um, while the rising diagonal carries 2 mA / sqrt(2) um = 1.414 mA/um.
    let mut plus = Sketch::default();
    let r_w = plus.diffusion("a", centered(-4000, 500, 360, 360));
    let r_s = plus.diffusion("a", centered(500, -4000, 360, 360));
    let r_n = plus.diffusion("a", centered(500, 4500, 360, 360));
    let r_e = plus.diffusion("a", centered(4500, 500, 360, 360));
    plus.add("m1", rect(-5000, 0, 5000, 1000), "a");
    plus.add("m1", rect(0, -5000, 1000, 5000), "a");
    let (report, problems) = report_of(
        "plus_crossing",
        &plus,
        &[held_at(
            "on",
            TT,
            &[(r_w, MA), (r_s, MA), (r_n, -MA), (r_e, -MA)],
        )],
        1.0,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    let diag = 1.0_f64.hypot(1.0);
    assert!((m1.worst.width_um - diag).abs() < 1e-9, "{:?}", m1.worst);
    assert!(
        (m1.worst.value_ma - 2.0 / diag).abs() < 1e-5,
        "{:?}",
        m1.worst
    );
}

/// Finding 3 & 5 regression: a 32-step opposing staircase (1,024 visible
/// diagonals) finishes quickly and collapses all overlapping over-limit
/// diagonals into one wire; exact integer diagonal-rectangle intersection works
/// past float rounding precision.
#[test]
fn opposing_staircase_grouping_and_exact_crosses() {
    // 1. Exact diagonal-rectangle intersection at D = 100_000_000 where f64
    // cross products round equal and lose a positive-length crossing.
    let d: i64 = 100_000_000;
    let section = Section {
        layer: "m1".to_string(),
        span: Span::Diagonal {
            x0: 0,
            y0: 0,
            x1: d,
            y1: d + 1,
        },
    };
    assert!(crosses(&section, &rect(d - 1, d - 1, d + 1, d)));
    assert!(!crosses(&section, &rect(d, 0, d + 10, d)));
    assert!(segments_meet(
        (0, 0),
        (d, d + 1),
        (d - 1, d),
        (d + 1, d - 1)
    ));

    // 2. Opposing staircase: 32 NW-out corners on the upper-left boundary and
    // 32 SE-out corners on the lower-right boundary, all 1,024 pairs mutually
    // visible inside the corridor and collapsing to a single over-limit wire.
    let steps = 32i64;
    let step = 400i64;
    let shift = steps * step;
    let pad = 3 * shift;
    let mut stair = Sketch::default();
    let r_in = stair.diffusion("a", centered(-2000, 0, 360, 360));
    stair.add("m1", rect(-4000, -pad, 0, shift), "a");
    for k in 0..steps {
        // Upper-left ascending steps: 32 NW-out corners at (k*step, k*step + shift).
        let x0 = k * step;
        let x1 = x0 + step;
        let y_top = (k + 1) * step + shift;
        stair.add("m1", rect(x0, -pad, x1, y_top), "a");
    }
    for k in 0..steps {
        // Lower-right ascending steps: 32 SE-out corners at (shift + k*step, k*step).
        let x0 = shift + k * step;
        let x1 = x0 + step;
        let y_bot = k * step;
        stair.add("m1", rect(x0, y_bot, x1, 2 * shift + pad), "a");
    }
    let far_x = 2 * shift;
    stair.add("m1", rect(far_x, shift, far_x + 4000, 2 * shift + pad), "a");
    stair.pin(
        "a",
        "m1",
        rect(far_x + 3000, shift, far_x + 4000, 2 * shift + pad),
    );
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let built = crate::networks(
        &stair.cell(),
        &rules_of(&tech, &stair.cell()),
        16.0,
        3.0,
        None,
    )
    .expect("staircase builds within budgets");
    let net = built.iter().find(|n| n.net == "a").expect("net a");
    let diag_indices: Vec<usize> = net
        .sections
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.span, Span::Diagonal { .. }))
        .map(|(k, _)| k)
        .collect();
    assert!(
        diag_indices.len() >= 800,
        "expected >= 800 unpruned diagonals, got {}",
        diag_indices.len()
    );
    let drawn = Drawn::of(net, &stair.cell(), &[]);
    let grouped = wires(net, &diag_indices, &drawn).expect("wires");
    assert_eq!(
        grouped.len(),
        1,
        "all {} overlapping diagonals must collapse into 1 wire, got {}",
        diag_indices.len(),
        grouped.len()
    );
    let (report, problems) = report_of(
        "staircase32",
        &stair,
        &[held_at("on", TT, &[(r_in, 50.0 * MA)])],
        16.0,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    assert_eq!(m1.over.len(), 3, "{:?}", m1.over);
}

/// Round-2 Finding 1 regression: GF180MCU's bidirectional peak-selected figure
/// is non-subadditive, so multi-section and sign-reversing KCL pruning must
/// inflate cutset widths by `1 + steady / reversing` rather than pruning at 1x.
#[test]
fn bidirectional_non_subadditive_diagonal_is_not_pruned() {
    // 1. 2 um square with four 1.4 um corner-aligned arms: the SW box-boundary
    // cutset has width 1.4 + 1.4 = 2.80 um <= 2.8284 um (diagonal length), so
    // a 1x KCL bound would prune the diagonal. Opposing peak-flipping waveforms
    // on the West and South arms stay under every limit on each arm while their
    // sum across the diagonal exceeds GF180MCU's bidirectional limit.
    let build_square = |with_zero_face: bool| {
        let mut s = Sketch::default();
        let r_w = s.diffusion("a", centered(-3000, 1300, 360, 360));
        let r_s = s.diffusion("a", centered(1300, -3000, 360, 360));
        let r_n = s.diffusion("a", centered(700, 5000, 360, 360));
        let r_e = s.diffusion("a", centered(5000, 700, 360, 360));
        s.add("m1", rect(0, 0, 2000, 2000), "a");
        s.add("m1", rect(-4000, 600, 0, 2000), "a");
        s.add("m1", rect(600, -4000, 2000, 0), "a");
        s.add("m1", rect(0, 2000, 1400, 6000), "a");
        s.add("m1", rect(2000, 0, 6000, 1400), "a");
        let mut cell = s.cell();
        let plate_idx = cell
            .shapes
            .iter()
            .position(|sh| &*sh.layer == "m1" && sh.rect == rect(0, 0, 2000, 2000))
            .expect("center square");
        if with_zero_face {
            cell.faces.push(crate::Face {
                key: 99999,
                plate: plate_idx,
                layer: std::sync::Arc::from("m1"),
                rect: rect(900, 900, 1100, 1100),
            });
        }
        (cell, r_w, r_s, r_n, r_e)
    };
    // Both arms have bottom_peak = 2.4 mA > top_peak = 2.25 mA (so GF180 picks
    // `down` ~ 0.65 mA, well below 1.4 * 1.0 = 1.40 mA), mean ~ 0.90 mA
    // (< 1.4 * 0.67 = 0.938 mA), and rms ~ 2.18 mA (well below 1.4 * rms_limit).
    // Their negative spikes sit at disjoint instants so their sum across the
    // 2.8284 um diagonal has top_peak = +4.5 mA > bottom_peak = 4.4 mA and picks
    // `up` ~ 3.01 mA -> 1.066 mA/um > 1.0 mA/um bidirectional limit.
    let times = [
        0.00, 0.001, 0.020, 0.021, 0.700, 0.701, 0.720, 0.721, 0.729, 0.730, 0.999, 1.00,
    ];
    let iw: Vec<f64> = [
        -2.4, -2.4, -2.4, 2.25, 2.25, 2.25, 2.25, 2.25, 2.25, -2.2, -2.2, -2.4,
    ]
    .into_iter()
    .map(|v| v * MA)
    .collect();
    let is: Vec<f64> = [
        2.25, 2.25, 2.25, 2.25, 2.25, -2.4, -2.4, -2.4, 2.25, -2.2, -2.2, 2.25,
    ]
    .into_iter()
    .map(|v| v * MA)
    .collect();
    let neg_iw: Vec<f64> = iw.iter().map(|&v| -v).collect();
    let neg_is: Vec<f64> = is.iter().map(|&v| -v).collect();
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");

    let run = |with_zero_face: bool| {
        let (cell, r_w, r_s, r_n, r_e) = build_square(with_zero_face);
        let state = over_at(
            "sw",
            TT,
            &times,
            &[
                (r_w, iw.clone()),
                (r_s, is.clone()),
                (r_n, neg_iw.clone()),
                (r_e, neg_is.clone()),
            ],
        );
        let (nets, problems) = measure_entering(
            &cell,
            &[],
            &rules_of(&tech, &cell),
            &tech,
            125.0,
            &[state],
            1.0,
            3.0,
        )
        .expect("measure_entering");
        assert!(problems.is_empty(), "{problems:?}");
        nets.iter()
            .find(|n| n.net == "a")
            .expect("net a")
            .layers
            .iter()
            .find(|l| l.layer == "m1")
            .expect("m1")
            .clone()
    };

    let m1_normal = run(false);
    let m1_control = run(true);
    let diag_um = 2.0_f64.hypot(2.0);
    assert!(
        !m1_normal.over.is_empty(),
        "bidirectional diagonal violation must not be pruned: {:?}",
        m1_normal.worst
    );
    assert!(
        (m1_normal.worst.width_um - diag_um).abs() < 1e-6,
        "expected diagonal width {diag_um}, got {:?}",
        m1_normal.worst
    );
    assert_eq!(m1_normal.worst.figure, "bidirectional");
    assert!(
        m1_normal.worst.value_ma > m1_normal.worst.limit_ma,
        "expected bidirectional violation > 1x limit, got {:?}",
        m1_normal.worst
    );
    assert!(
        (m1_normal.worst.value_ma - m1_control.worst.value_ma).abs() < 1e-9,
        "normal ({:?}) must match unpruned control ({:?})",
        m1_normal.worst,
        m1_control.worst
    );

    // 2. Exact peak-tie waveform through a rising diagonal whose single-section
    // North overhang carries the exact opposite sign (`I_diag = -I_N`): with
    // `top == bottom`, negating flips GF180's `higher = top >= bottom` tie-break
    // from `up` to `down`, so `multi_factor` keeps the rising diagonal.
    let mut rising_tie = Sketch::default();
    let r_n = rising_tie.diffusion("a", centered(500, 4500, 360, 360));
    rising_tie.add("m1", rect(0, 1050, 1000, 6000), "a");
    rising_tie.add("m1", rect(-400, 0, 1000, 1050), "a");
    rising_tie.add("m1", rect(0, 0, 1400, 1050), "a");
    rising_tie.add("m1", rect(0, -4000, 1000, 0), "a");
    rising_tie.pin("a", "m1", rect(0, -4000, 1000, -3000));
    let tie_times = [0.0, 0.635, 0.636, 0.999, 1.0];
    let tie_i: Vec<f64> = [2.35, 2.35, -2.35, -2.35, 2.35]
        .into_iter()
        .map(|v| v * MA)
        .collect();
    let tie_cell = rising_tie.cell();
    let (tie_nets, tie_problems) = measure_entering(
        &tie_cell,
        &[],
        &rules_of(&tech, &tie_cell),
        &tech,
        125.0,
        &[over_at("tie", TT, &tie_times, &[(r_n, tie_i)])],
        1.0,
        3.0,
    )
    .expect("measure_entering");
    assert!(tie_problems.is_empty(), "{tie_problems:?}");
    let tie_m1 = tie_nets
        .iter()
        .find(|n| n.net == "a")
        .expect("net a")
        .layers
        .iter()
        .find(|l| l.layer == "m1")
        .expect("m1");
    let tie_diag_um = 1.0_f64.hypot(1.05);
    assert!(
        !tie_m1.over.is_empty(),
        "rising opposite-sign peak-tie diagonal violation must not be pruned: {:?}",
        tie_m1.worst
    );
    assert!(
        (tie_m1.worst.width_um - tie_diag_um).abs() < 1e-6,
        "expected rising diagonal width {tie_diag_um}, got {:?}",
        tie_m1.worst
    );
}

/// Round-2 Finding 3 regression: exact budgeted Bentley-Ottmann diagonal
/// grouping handles 4,096 parallel disjoint overlapping-bbox segments rapidly,
/// handles 3-way rational crossings, collinear overlaps, T-junctions, vertical
/// segments, extreme i64 coordinates, a 2,048 x 2,048 crossing grid, matches
/// brute-force `segments_meet` on randomized inputs, and refuses when its step
/// budget is exceeded.
#[test]
fn diagonal_grouping_bentley_ottmann_cases_and_budget() {
    let run_groups =
        |segs: &[(i64, i64, i64, i64)], budget: usize| -> Result<Vec<Vec<usize>>, Raised> {
            let mut sets = Sets::default();
            let mut diags = Vec::with_capacity(segs.len());
            for (i, &(x0, y0, x1, y1)) in segs.iter().enumerate() {
                sets.add();
                let ((x0, y0), (x1, y1)) = if (x0, y0) <= (x1, y1) {
                    ((x0, y0), (x1, y1))
                } else {
                    ((x1, y1), (x0, y0))
                };
                diags.push(DiagSeg {
                    idx: i,
                    x0,
                    y0,
                    x1,
                    y1,
                });
            }
            let mut steps_left = budget;
            group_diagonals_with_budget(diags, &mut sets, &mut steps_left)?;
            let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
            for i in 0..segs.len() {
                by_root.entry(sets.find(i)).or_default().push(i);
            }
            let mut groups: Vec<Vec<usize>> = by_root.into_values().collect();
            for g in &mut groups {
                g.sort_unstable();
            }
            groups.sort_unstable();
            Ok(groups)
        };

    // 1. 4,096 parallel disjoint segments with distinct endpoints and mutually
    // overlapping bounding boxes.
    let parallel: Vec<(i64, i64, i64, i64)> =
        (0..4096i64).map(|k| (k, 0, k + 10_000, 10_000)).collect();
    let mut steps_left = MOST_GROUPING_STEPS;
    let mut sets = Sets::default();
    let parallel_diags: Vec<DiagSeg> = parallel
        .iter()
        .enumerate()
        .map(|(i, &(x0, y0, x1, y1))| {
            sets.add();
            DiagSeg {
                idx: i,
                x0,
                y0,
                x1,
                y1,
            }
        })
        .collect();
    group_diagonals_with_budget(parallel_diags, &mut sets, &mut steps_left).expect("parallel");
    let used = MOST_GROUPING_STEPS - steps_left;
    assert!(
        used < 1_000_000,
        "4,096 parallel disjoint segments should take O(D log D) steps, used {used}"
    );
    let unique_roots: HashSet<usize> = (0..4096).map(|i| sets.find(i)).collect();
    assert_eq!(unique_roots.len(), 4096);

    // 2. Three segments meeting at a single non-integer rational point (1/3, 2/3)
    // with distinct denominators, plus a disjoint parallel segment.
    let rational = [(0, 0, 1, 2), (0, 1, 1, 0), (-1, 0, 3, 2), (10, 0, 11, 2)];
    let groups = run_groups(&rational, MOST_GROUPING_STEPS).expect("rational");
    assert_eq!(groups, vec![vec![0, 1, 2], vec![3]]);

    // 3. Collinear overlap, T-junction (endpoint on interior), and vertical crossing.
    let degenerate = [
        (0, 0, 4, 4),
        (2, 2, 6, 6),
        (5, 5, 8, 2),
        (7, 0, 7, 10),
        (20, 0, 25, 5),
    ];
    let groups = run_groups(&degenerate, MOST_GROUPING_STEPS).expect("degenerate");
    assert_eq!(groups, vec![vec![0, 1, 2, 3], vec![4]]);

    // 4. Extreme i64 coordinates (full 64-bit dynamic range, testing U384/S384).
    let hi = i64::MAX - 10;
    let lo = i64::MIN + 10;
    let extreme = [(lo, lo, hi, hi), (lo, hi, hi, lo), (lo, lo + 5, hi - 5, hi)];
    let groups = run_groups(&extreme, MOST_GROUPING_STEPS).expect("extreme");
    assert_eq!(groups, vec![vec![0, 1, 2]]);

    // 5. Randomized cross-check against exact brute-force `segments_meet`.
    let mut seed: u64 = 0x5eed_cafe_1234_5678;
    let mut next_u64 = || -> u64 {
        seed = splitmix64(seed);
        seed
    };
    for _ in 0..40 {
        let n = 24usize;
        let mut segs = Vec::with_capacity(n);
        for _ in 0..n {
            let x0 = (next_u64() % 13) as i64 - 6;
            let y0 = (next_u64() % 13) as i64 - 6;
            let dx = (next_u64() % 7) as i64;
            let dy = (next_u64() % 13) as i64 - 6;
            segs.push((x0, y0, x0 + dx, y0 + dy));
        }
        let got = run_groups(&segs, MOST_GROUPING_STEPS).expect("random");
        let mut oracle = Sets::default();
        for _ in 0..n {
            oracle.add();
        }
        for i in 0..n {
            for j in i + 1..n {
                if segments_meet(
                    (segs[i].0, segs[i].1),
                    (segs[i].2, segs[i].3),
                    (segs[j].0, segs[j].1),
                    (segs[j].2, segs[j].3),
                ) {
                    oracle.union(i, j);
                }
            }
        }
        let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in 0..n {
            by_root.entry(oracle.find(i)).or_default().push(i);
        }
        let mut expected: Vec<Vec<usize>> = by_root.into_values().collect();
        for g in &mut expected {
            g.sort_unstable();
        }
        expected.sort_unstable();
        assert_eq!(got, expected, "mismatch on {segs:?}");
    }

    // 6. A 128 x 128 crossing grid collapses to 1 wire, while a dense
    // 2,048 x 2,048 distinct-endpoint crossing grid (4,194,304 crossings) is
    // cleanly refused by `MOST_GROUPING_STEPS` rather than running unbounded.
    let mut small_grid = Vec::with_capacity(256);
    for k in 0..128i64 {
        small_grid.push((0, k * 2, 10_000, k * 2 + 10_000));
        small_grid.push((0, k * 2 + 10_000, 10_000, k * 2));
    }
    let groups = run_groups(&small_grid, MOST_GROUPING_STEPS).expect("128x128 grid");
    assert_eq!(groups.len(), 1);

    let mut dense_grid = Vec::with_capacity(4096);
    for k in 0..2048i64 {
        dense_grid.push((0, k * 2, 10_000, k * 2 + 10_000));
        dense_grid.push((0, k * 2 + 10_000, 10_000, k * 2));
    }
    assert!(matches!(
        run_groups(&dense_grid, MOST_GROUPING_STEPS),
        Err(Raised::Memory(ref msg)) if msg.contains("grouping steps")
    ));

    // 7. Tight step budget returns Raised::Memory.
    let err = run_groups(&parallel[..64], 10);
    assert!(
        matches!(err, Err(Raised::Memory(ref msg)) if msg.contains("grouping steps")),
        "{err:?}"
    );

    // 8. Many duplicate verticals in one slab must remove in O(1) per segment
    // without quadratic scans, and still union cleanly with crossing segments.
    let mut dup_verticals = Vec::with_capacity(16_385);
    for _ in 0..16_384 {
        dup_verticals.push((0, 0, 0, 1));
    }
    dup_verticals.push((-1, 0, 0, 2));
    let groups = run_groups(&dup_verticals, 1_500_000).expect("16384 verticals within 1.5M steps");
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].len(), 16_384);
    assert_eq!(groups[1], vec![16_384]);

    // Replace the disjoint segment with one crossing `(0, 0)-(0, 1)` at `(0, 1/2)`:
    // all 16,385 must collapse into one component in O(N log N) steps.
    dup_verticals[16_384] = (-1, 0, 1, 1);
    let crossed = run_groups(&dup_verticals, 1_500_000).expect("16384 verticals crossing");
    assert_eq!(crossed.len(), 1);
    assert_eq!(crossed[0].len(), 16_385);
}

/// Round-2 Finding 4 regression: at coordinates >= 2^53 nm where `f64` rounds
/// grid lines apart, certificate widths must use the reported `Span::Axis`
/// widths rather than exact integer widths so a narrower diagonal is never
/// pruned by an orthogonal span whose reported width rounded up.
#[test]
fn high_coordinate_certificate_uses_reported_span_widths() {
    let y_base: i64 = 1i64 << 53;
    // At y_base = 2^53, `(y_base + 7) as f64 == y_base + 8` and
    // `(y_base + 3) as f64 == y_base + 4`. Left arm has exact height 7 nm
    // (<= sqrt(52) = 7.2111 nm), while its reported Span::Axis height rounds up
    // to 8 nm (> sqrt(52) nm). Diagonal (100, y_base + 7) -> (106, y_base + 3)
    // has length sqrt(52) nm. At 5.1 uA, the 8 nm orthogonal span reads
    // 0.6375 mA/um (< 0.67) while the diagonal reads 0.7072 mA/um (> 0.67).
    let mut s = Sketch::default();
    let r_in = s.diffusion("a", centered(-500, y_base, 360, 360));
    s.add("m1", rect(-1000, y_base - 500, 0, y_base + 500), "a");
    s.add("m1", rect(0, y_base, 106, y_base + 7), "a");
    s.add("m1", rect(100, y_base + 3, 200, y_base + 11), "a");
    s.add("m1", rect(200, y_base - 500, 1200, y_base + 500), "a");
    s.pin("a", "m1", rect(600, y_base - 500, 1200, y_base + 500));

    let (report, problems) = report_of(
        "high_y_staircase",
        &s,
        &[held_at("on", TT, &[(r_in, 5.1e-6)])],
        1.0,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    let diag_um = 52.0_f64.sqrt() / 1000.0;
    assert!(
        (m1.worst.width_um - diag_um).abs() < 1e-9,
        "expected diagonal width {diag_um}, got {:?}",
        m1.worst
    );
    assert!(
        (m1.worst.value_ma - 5.1e-3 / diag_um).abs() < 1e-4,
        "expected ~0.7072 mA/um on diagonal, got {:?}",
        m1.worst
    );
    assert!(
        !m1.over.is_empty(),
        "diagonal violation (0.7072 > 0.67 mA/um) must be reported"
    );
}

/// Round-3 Finding 1 regression: when a pin's exact integer rect stops strictly
/// before a certificate boundary (`x1 = X - 1 < X`) at `X = 2^54` nm, its
/// rounded mesh exit points land on `x = X` and short cells across the west
/// certificate boundary. Obstacle checks use rounded mesh coordinates so the
/// diagonal is not pruned and exposes the ~0.894 mA/um violation (> 0.670 limit).
#[test]
fn pin_rounding_onto_certificate_boundary_is_not_pruned() {
    let x: i64 = 1i64 << 54;
    let build_cell = |extra_zero_face: bool| -> Cell {
        let mut faces = vec![crate::Face {
            key: 1,
            plate: 1,
            layer: "m1".into(),
            rect: rect(x + 12, 12, x + 20, 20),
        }];
        if extra_zero_face {
            faces.push(crate::Face {
                key: 2,
                plate: 0,
                layer: "m1".into(),
                rect: rect(x, 1, x + 4, 2),
            });
        }
        Cell {
            shapes: vec![
                crate::Shape {
                    layer: "m1".into(),
                    rect: rect(x - 12, 0, x + 8, 8),
                    net: "a".into(),
                },
                crate::Shape {
                    layer: "m1".into(),
                    rect: rect(x, 4, x + 24, 24),
                    net: "a".into(),
                },
            ],
            pins: vec![crate::Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: rect(x - 2, 1, x - 1, 2),
            }],
            faces,
        }
    };
    let state = entering(None, &[(1, vec![8e-6])]);
    let (bare_nets, bare_problems) =
        measured(&build_cell(false), &[], std::slice::from_ref(&state)).expect("bare");
    assert!(bare_problems.is_empty(), "{bare_problems:?}");
    let (ctrl_nets, ctrl_problems) =
        measured(&build_cell(true), &[], std::slice::from_ref(&state)).expect("control");
    assert!(ctrl_problems.is_empty(), "{ctrl_problems:?}");

    let bare_m1 = &bare_nets[0].layers[0];
    let ctrl_m1 = &ctrl_nets[0].layers[0];
    let expected_ma_per_um = 8e-3 / (8.0_f64.hypot(4.0) / 1000.0);
    assert!(
        (bare_m1.worst.value_ma - expected_ma_per_um).abs() < 1e-4,
        "expected ~{expected_ma_per_um} mA/um on diagonal, got {:?}",
        bare_m1.worst
    );
    assert!(
        (bare_m1.worst.ratio - ctrl_m1.worst.ratio).abs() < 1e-9,
        "bare ({}) and control ({}) must match",
        bare_m1.worst.ratio,
        ctrl_m1.worst.ratio
    );
    assert_eq!(
        bare_m1.over.len(),
        1,
        "expected 1 EM violation: {:?}",
        bare_m1.over
    );
}

/// Round-9 Finding 4B regression: `group_diagonals_with_budget` must charge
/// its sorting passes to `steps_left` so exhausting the budget during endpoint
/// hashing refuses before sorting rather than running an uncharged `O(n log n)`
/// sort with zero remaining budget.
#[test]
fn group_diagonals_charges_sorting_to_budget() {
    let n = 65_536usize;
    let make_diags = || -> Vec<DiagSeg> {
        (0..n)
            .map(|i| {
                let j = ((40_503 * i) % n) as i64;
                DiagSeg {
                    idx: i,
                    x0: 3 * j,
                    y0: 0,
                    x1: 3 * j + 1,
                    y1: 1,
                }
            })
            .collect()
    };

    let mut sets = Sets::default();
    for _ in 0..n {
        sets.add();
    }
    let mut tight = n;
    let err = group_diagonals_with_budget(make_diags(), &mut sets, &mut tight);
    assert!(
        matches!(&err, Err(Raised::Memory(msg)) if msg.contains("grouping steps")),
        "expected grouping step budget error once hashing exhausted budget, got {err:?}"
    );
    assert_eq!(tight, 0);

    let mut full_sets = Sets::default();
    for _ in 0..n {
        full_sets.add();
    }
    let mut full = MOST_GROUPING_STEPS;
    group_diagonals_with_budget(make_diags(), &mut full_sets, &mut full)
        .expect("65536 disjoint segments within full grouping budget");
    let spent = MOST_GROUPING_STEPS - full;
    assert!(
        spent > n * 10,
        "expected O(n log n) sort comparisons to be charged, only spent {spent}"
    );
    let roots: HashSet<usize> = (0..n).map(|i| full_sets.find(i)).collect();
    assert_eq!(roots.len(), n);
}

/// Round-10 Finding 4B regression: `sweep_slab` must charge `O(log |events|)`
/// per `BTreeMap` endpoint insertion and pop rather than a flat 1 step per
/// segment, refusing cleanly before inserting thousands of events on a tight
/// budget.
#[test]
fn sweep_slab_charges_btree_event_operations() {
    // 2,048 disjoint parallel diagonals stacked inside one overlapping (x, y)
    // slab so every segment enters `sweep_slab` and inserts 2 distinct events
    // into `events: BTreeMap<ExactPoint, SweepEvent>`.
    let n = 2_048usize;
    let make_slab = || -> Vec<DiagSeg> {
        (0..n)
            .map(|i| {
                let k = i as i64;
                DiagSeg {
                    idx: i,
                    x0: k,
                    y0: 10_000 - k,
                    x1: k + 10_000,
                    y1: 20_000 - k,
                }
            })
            .collect()
    };

    // Run once on full budget to measure exact spend.
    let mut full_sets = Sets::default();
    for _ in 0..n {
        full_sets.add();
    }
    let mut full = MOST_GROUPING_STEPS;
    group_diagonals_with_budget(make_slab(), &mut full_sets, &mut full)
        .expect("2048 parallel segments within full budget");
    let spent = MOST_GROUPING_STEPS - full;
    // Endpoint hashing + x/y sorts + slab scans take ~5*n steps on already-sorted
    // parallel segments; charging `2 * binary_search_steps(|events|)` per segment
    // insertion plus `binary_search_steps(|events|)` per pop adds > 25*n steps.
    assert!(
        spent > n * 30,
        "expected O(n log n) BTreeMap event cost (> {}), only spent {spent}",
        n * 30
    );

    // A tight budget of `spent - 1` must refuse with a grouping-steps MemoryError.
    let mut tight_sets = Sets::default();
    for _ in 0..n {
        tight_sets.add();
    }
    let mut tight = spent - 1;
    let err = group_diagonals_with_budget(make_slab(), &mut tight_sets, &mut tight);
    assert!(
        matches!(&err, Err(Raised::Memory(msg)) if msg.contains("grouping steps")),
        "expected grouping step budget error at spent - 1, got {err:?}"
    );
}
