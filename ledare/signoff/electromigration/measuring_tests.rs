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
                    low: 0,
                    high: 1,
                },
                exact_at: None,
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
        low: 0,
        high: 4,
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
        MeshSize::UNIT,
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
        MeshSize::UNIT,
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
    crate::each_network(
        cell,
        &rules_of(&tech, cell),
        MeshSize::UNIT,
        3.0,
        None,
        |n| {
            if n.net == net {
                found = Some(n);
            }
            Ok::<(), Raised>(())
        },
    )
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
    let found = measure_entering(
        &cell,
        &[],
        &rules,
        &tech,
        125.0,
        &states,
        MeshSize::UNIT,
        3.0,
    );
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
                    low: 0,
                    high: 10,
                },
                exact_at: None,
            },
            Section {
                layer: "y".to_string(),
                span: Span::Axis {
                    axis: Axis::X,
                    at: 0.0,
                    low: 0,
                    high: 10,
                },
                exact_at: None,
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
        figures_over(&[1.0], &[&period], &[0], &ats, None, None),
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
    let section = |high: i64| Section {
        layer: "m1".to_string(),
        span: Span::Axis {
            axis: Axis::X,
            at: 0.0,
            low: 0,
            high,
        },
        exact_at: None,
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
        sections: vec![section(400), section(200)],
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
    size: MeshSize,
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
    assert_eq!(across, [(false, true), (true, false)], "{:?}", m1.over);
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
    for size in [MeshSize::UNIT, MeshSize::inv_pow2(1)] {
        let (report, problems) = report_of(
            "landing",
            &cell,
            &[held_at("on", TT, &[(region, 0.1 * MA)])],
            size,
        );
        assert!(problems.is_empty(), "{size:?}: {problems:?}");
        let m2 = &layer_of(&report, "a", "m2").worst;
        assert!(
            almost(m2.value_ma, 0.05 / 0.8, 9),
            "{size:?}: {}",
            m2.value_ma
        );
        assert_eq!(m2.width_um, 0.8, "{size:?}");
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
    let entering = product(&feeds, &[0], |_, r| amperes(r));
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
    let entering = product(&feeds, &(0..amperes.len()).collect::<Vec<_>>(), |i, _| {
        amperes[i]
    });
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
    let into_feeds = product(&feeds, &[0], |_, r| if r == region { MA } else { 0.0 });
    let _ = column;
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
            for (k, (&row, &face)) in network.rows.iter().zip(&network.columns).enumerate() {
                through[row as usize] += f64::from(network.sign(k)) * edges[count + face as usize];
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
    let mut middle: Vec<((i64, i64), f64)> = Vec::new();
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
            let (span, carried) = ((low, high), f * ((high - low) as f64) / 1000.0);
            match middle.iter_mut().find(|(at, _)| *at == span) {
                Some((_, value)) => *value = carried,
                None => middle.push((span, carried)),
            }
        }
    }
    middle.sort_by_key(|m| m.0.0);
    let spans: Vec<(i64, i64)> = middle.iter().map(|m| m.0).collect();
    assert_eq!(spans, [(0, 800), (1600, 1900)]);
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
                low: 0,
                high: 1000,
            },
            exact_at: None,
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
    assert_eq!((&feeds.nodes, &feeds.regions), (&vec![0, 2], &vec![7, 9]));
    assert_eq!(
        feeds.node_shares,
        [vec![(0, 0.75)], vec![(0, 0.25), (1, 1.0)]]
    );
    assert_eq!(
        feeds.region_shares,
        [vec![(0, 0.75), (1, 0.25)], vec![(1, 1.0)]]
    );
    // 4 A into 7 and 1 A into 9: 3 A into node 0, and 1 A and 1 A into 2.
    let into: Vec<f64> = product(&feeds, &[0], |_, r| if r == 7 { 4.0 } else { 1.0 })
        .into_iter()
        .map(|row| row[0])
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
            exact_at: None,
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
        let (report, problems) = report_of(
            "corner",
            &cell,
            &[held_at("on", TT, &[(region, MA)])],
            MeshSize::UNIT,
        );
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
    let (report, problems) = report_of(
        "dac_vss",
        &cell,
        &[held_at("on", TT, &[(region, MA)])],
        MeshSize::UNIT,
    );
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
        MeshSize::UNIT,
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
        MeshSize::UNIT,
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

    let (coarse, problems) = report_of(
        "loop",
        &cell,
        &[held_at("on", TT, &[(region, MA)])],
        MeshSize::UNIT,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let (fine, problems) = report_of(
        "loop",
        &cell,
        &[held_at("on", TT, &[(region, MA)])],
        MeshSize::inv_pow2(1),
    );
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
        MeshSize::UNIT,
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
    // cap carrying no exit current): at both unit and half mesh size (which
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
    for size in [MeshSize::UNIT, MeshSize::inv_pow2(1)] {
        let (report, problems) = report_of(
            "via_in_corner",
            &with_via,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size:?}: {problems:?}");
        let m1 = report.nets[0]
            .layers
            .iter()
            .find(|l| l.layer == "m1")
            .expect("m1");
        assert!(
            (m1.worst.width_um - diag).abs() < 1e-9,
            "size {size:?}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag).abs() < 1e-6,
            "size {size:?}: {:?}",
            m1.worst
        );
    }
}

/// Diagonal cuts are built against the network's final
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
    for size in [MeshSize::UNIT, MeshSize::inv_pow2(1)] {
        let (report, problems) = report_of(
            "high_pin",
            &high_pin,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size:?}: {problems:?}");
        let m1 = layer_of(&report, "a", "m1");
        assert!(
            (m1.worst.width_um - diag_300).abs() < 1e-9,
            "size {size:?}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag_300).abs() < 1e-6,
            "size {size:?}: {:?}",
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
    for size in [MeshSize::UNIT, MeshSize::inv_pow2(1)] {
        let (report, problems) = report_of(
            "two_vias",
            &two_vias,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size:?}: {problems:?}");
        let m1 = layer_of(&report, "a", "m1");
        assert!(
            (m1.worst.width_um - diag_300).abs() < 1e-9,
            "size {size:?}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag_300).abs() < 1e-6,
            "size {size:?}: {:?}",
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
    for size in [MeshSize::UNIT, MeshSize::inv_pow2(1)] {
        let (report, problems) = report_of(
            "wide_cut",
            &wide_cut,
            &[held_at("on", TT, &[(region, MA)])],
            size,
        );
        assert!(problems.is_empty(), "size {size:?}: {problems:?}");
        let m1 = layer_of(&report, "a", "m1");
        assert!(
            (m1.worst.width_um - diag_300).abs() < 1e-9,
            "size {size:?}: {:?}",
            m1.worst
        );
        assert!(
            (m1.worst.value_ma - 1.0 / diag_300).abs() < 1e-6,
            "size {size:?}: {:?}",
            m1.worst
        );
    }

    // 4. Unmeasurable crossing: a horizontal pin whose left and right exits sit
    // on opposite sides of the diagonal and are bridged onto the same electrical
    // root by a via straddling the overlap.
    let mut opposite_pins = Sketch::default();
    opposite_pins.add("m3", rect(0, 0, 10000, 1500), "a");
    opposite_pins.add("m3", rect(9750, 1250, 11250, 11250), "a");
    opposite_pins.add("via2", rect(9750, 1250, 10000, 1500), "a");
    opposite_pins.add("m2", rect(9750, 1250, 10000, 1500), "a");
    opposite_pins.pin("a", "m3", rect(9760, 1340, 9990, 1410));
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");
    let built = crate::networks(
        &opposite_pins.cell(),
        &rules_of(&tech, &opposite_pins.cell()),
        MeshSize::UNIT,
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
        MeshSize::UNIT,
        3.0,
        None,
    );
    assert!(
        matches!(built, Err(Raised::Electromigration(ref msg)) if msg.contains("no unshorted faces")),
        "{built:?}"
    );
}

/// Orthogonal-cutset pruning keeps a diagonal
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
        MeshSize::UNIT,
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
        MeshSize::UNIT,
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

/// A 32-step opposing staircase (1,024 visible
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
        exact_at: None,
    };
    assert!(crosses(&section, &rect(d - 1, d - 1, d + 1, d)));
    assert!(!crosses(&section, &rect(d, 0, d + 10, d)));
    assert!(crate::diagonal_groups::segments_meet(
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
        MeshSize::int(16),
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
    let stair_cell = stair.cell();
    let drawn = Drawn::of(net, &stair_cell, &[]);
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
        MeshSize::int(16),
    );
    assert!(problems.is_empty(), "{problems:?}");
    let m1 = layer_of(&report, "a", "m1");
    assert_eq!(m1.over.len(), 3, "{:?}", m1.over);
}

/// GF180MCU's bidirectional peak-selected figure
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
            MeshSize::UNIT,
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
        MeshSize::UNIT,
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

/// At coordinates >= 2^53 nm where `f64` rounds world endpoints apart,
/// `Span::Axis` retains exact integer endpoints so the 7 nm left arm preserves
/// its exact physical width and current density (`~0.7286 mA/um > 0.67`),
/// matching the untranslated origin-centered staircase and exposing the
/// over-limit violation without rounding inflation.
#[test]
fn high_coordinate_axis_span_preserves_exact_width_and_verdict() {
    let build = |y_base: i64| -> ElectromigrationReport {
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
            MeshSize::UNIT,
        );
        assert!(problems.is_empty(), "{problems:?}");
        report
    };
    let base_report = build(0);
    let high_report = build(1i64 << 53);
    let m1_base = layer_of(&base_report, "a", "m1");
    let m1_high = layer_of(&high_report, "a", "m1");
    assert!(
        (m1_high.worst.width_um - 0.007).abs() < 1e-12,
        "expected exact 7 nm arm width, got {:?}",
        m1_high.worst
    );
    assert!(
        (m1_high.worst.width_um - m1_base.worst.width_um).abs() < 1e-12,
        "translated width drifted: base={:?} high={:?}",
        m1_base.worst,
        m1_high.worst
    );
    assert!(
        (m1_high.worst.value_ma - m1_base.worst.value_ma).abs() < 1e-9,
        "translated density drifted: base={:?} high={:?}",
        m1_base.worst,
        m1_high.worst
    );
    assert!(
        (m1_high.worst.value_ma - 5.1e-3 / 0.007).abs() < 1e-4,
        "expected ~0.7286 mA/um on 7 nm arm, got {:?}",
        m1_high.worst
    );
    assert!(
        !m1_high.over.is_empty(),
        "7 nm arm violation (0.7286 > 0.67 mA/um) must be reported"
    );
}

/// Two over-limit sections with a 1 nm transverse overlap at `[2^53, 2^53 + 1]`
/// and an uncovered longitudinal gap must stay separate wire groups just as at
/// the origin, rather than collapsing `[2^53, 2^53 + 1]` in `f64` and merging
/// across the gap.
#[test]
fn over_limit_wire_grouping_does_not_merge_1nm_overlap_across_gap_past_2_to_53() {
    let check_at = |y_base: i64| -> usize {
        let mut s = Sketch::default();
        // Two disconnected `m1` pieces on the same net with 6 nm narrow wires
        // whose transverse spans `[y_base - 5, y_base + 1]` and `[y_base, y_base + 6]`
        // overlap by exactly 1 nm (`[y_base, y_base + 1]`) across an uncovered
        // longitudinal gap `x ∈ [80, 120]`, while every piece's own cell edges
        // stay >= 5 nm apart so world `f64` edges stay distinct at `2^53`.
        let r_left = s.diffusion("a", centered(-200, y_base - 200, 200, 200));
        s.add("m1", rect(-400, y_base - 400, 0, y_base + 1), "a");
        s.add("m1", rect(0, y_base - 5, 30, y_base + 1), "a");
        s.add("m1", rect(30, y_base - 400, 80, y_base + 1), "a");
        s.pin("a", "m1", rect(40, y_base - 300, 70, y_base - 200));

        let r_right = s.diffusion("a", centered(400, y_base + 200, 200, 200));
        s.add("m1", rect(120, y_base, 170, y_base + 400), "a");
        s.add("m1", rect(170, y_base, 200, y_base + 6), "a");
        s.add("m1", rect(200, y_base, 600, y_base + 400), "a");
        s.pin("a", "m1", rect(130, y_base + 200, 160, y_base + 300));

        let (report, problems) = report_of(
            "gap_wires",
            &s,
            &[held_at("on", TT, &[(r_left, 4.5e-6), (r_right, 4.5e-6)])],
            MeshSize::Unbounded,
        );
        assert!(problems.is_empty(), "{problems:?}");
        layer_of(&report, "a", "m1").over.len()
    };
    let base_groups = check_at(0);
    let high_groups = check_at(1i64 << 53);
    assert_eq!(
        base_groups, 2,
        "expected two separate over-limit wires at origin"
    );
    assert_eq!(
        high_groups, base_groups,
        "1 nm transverse overlap at [2^53, 2^53+1] must not merge across uncovered gap"
    );
}

/// `covered()` must run in `O(M log M)` even when `N` disjoint rectangles with
/// distinct X and Y edges sit inside one covering rectangle (indexed last) or
/// two abutting covering halves, and still detect a 1 nm uncovered hole.
#[test]
fn covered_sweep_line_handles_many_nested_disjoint_rects_in_n_log_n() {
    let n = 1_500i64;
    let width = 4 * n;
    let height = 4 * n;
    let build_index = |rects: &[Rect]| -> crate::Index {
        let mut idx = crate::Index::default();
        for (k, r) in rects.iter().enumerate() {
            idx.add(k, r).expect("index within cap");
        }
        idx
    };

    // Case 1: N small disjoint rectangles with distinct X and Y edges inside
    // one covering rectangle indexed last.
    let mut one_cover = Vec::with_capacity(n as usize + 1);
    for k in 0..n {
        one_cover.push(rect(2 * k + 1, 2 * k + 1, 2 * k + 2, 2 * k + 2));
    }
    one_cover.push(rect(0, 0, width, height));
    let strip = Strip {
        axis: Axis::X,
        first: 0.0,
        last: width as f64,
        low: 0,
        high: height,
    };
    assert!(covered(&one_cover, &build_index(&one_cover), &strip));

    // Case 2: N small disjoint rectangles inside two abutting covering halves
    // (defeating any single-rectangle fast path).
    let mut two_halves = one_cover[..n as usize].to_vec();
    two_halves.push(rect(0, 0, width / 2, height));
    two_halves.push(rect(width / 2, 0, width, height));
    assert!(covered(&two_halves, &build_index(&two_halves), &strip));

    // Case 3: leave a 1 nm uncovered slit between the two halves -> must be false.
    let mut with_gap = one_cover[..n as usize].to_vec();
    with_gap.push(rect(0, 0, width / 2 - 1, height));
    with_gap.push(rect(width / 2, 0, width, height));
    assert!(!covered(&with_gap, &build_index(&with_gap), &strip));
}

/// When a pin's exact integer rect stops strictly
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
    // Piece-local exact coordinates keep the pin strictly west of x = X so the
    // 8 nm vertical neck carries all 8 uA (1.000 mA/um > 0.670 mA/um limit) and
    // bounds the 8.944 nm diagonal cleanly.
    let expected_ma_per_um = 8e-3 / (8.0 / 1000.0);
    assert!(
        (bare_m1.worst.value_ma - expected_ma_per_um).abs() < 1e-4,
        "expected ~{expected_ma_per_um} mA/um on 8 nm neck, got {:?}",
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

/// Streaming `measure_states`: two nets whose combined cells exceed a per-net
/// cap pass under streaming while failing under collecting budgets; exceeding
/// `total_cells` fails with top-3 `(net, layer)` contributors; `contactless`
/// problems across states precede `no_pin` problems across nets (while zero-
/// current contacted nets still mark their regions as contacted); and
/// `!held.is_empty()` shape-index bounds checks (cuts then wire shapes) still
/// fire cleanly.
#[test]
fn measure_states_streaming_budgets_problem_order_and_held_bounds() {
    let tech = Tech::new(gf180()).expect("gf180mcuD's rules");

    // 1. Two pinned nets carrying 1 mA each: verify streaming budget lift and total cap.
    let mut two_shapes = vec![("m1", rect(0, 0, 5000, 400), "a")];
    let r_a = two_shapes.len() as i64;
    contacted(&mut two_shapes, "a", rect(70, 70, 360, 360));
    two_shapes.push(("m1", rect(0, 2000, 5000, 2400), "b"));
    let r_b = two_shapes.len() as i64;
    contacted(&mut two_shapes, "b", rect(70, 2070, 360, 2360));
    let two_cell = cell_of(
        &two_shapes,
        &[
            ("a", "m1", rect(4600, 0, 5000, 400)),
            ("b", "m1", rect(4600, 2000, 5000, 2400)),
        ],
    );
    let two_rules = rules_of(&tech, &two_cell);
    let built_two =
        crate::networks(&two_cell, &two_rules, MeshSize::UNIT, 3.0, None).expect("networks");
    assert_eq!(built_two.len(), 2);
    // Find each net's exact pre-cut raw mesh cell count via a single-net probe
    // (cuts merge multiple cells under a contact into fewer electrical nodes).
    let raw_cells = |net_name: &str| -> usize {
        let mut lo = 1usize;
        let mut hi = 4096usize;
        let only: HashSet<String> = [net_name.to_string()].into_iter().collect();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let b = NetworkBudgets {
                net_cells: mid,
                total_cells: mid,
                ..NetworkBudgets::collecting()
            };
            let ok = crate::each_network_with_budgets(
                &two_cell,
                &two_rules,
                MeshSize::UNIT,
                3.0,
                Some(&only),
                crate::mesh::LayerSections::CurrentDensity(1.0),
                None,
                b,
                |_| Ok::<(), ()>(()),
            )
            .is_ok();
            if ok {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    };
    let cells_a = raw_cells("a");
    let cells_b = raw_cells("b");
    let per_net_cap = cells_a.max(cells_b);
    let combined_min = cells_a + cells_b;
    assert!(per_net_cap < combined_min);

    let dc_state = entering(None, &[(r_a, vec![1e-3]), (r_b, vec![1e-3])]);
    let states = [State::Held(&dc_state)];
    let baseline = measure_states(
        &two_cell,
        &[],
        &two_rules,
        &tech,
        125.0,
        &states,
        MeshSize::UNIT,
        3.0,
    )
    .expect("baseline measure_states");

    // Streaming passes when combined cells > net_cells but <= total_cells.
    let streaming_budgets = NetworkBudgets {
        net_cells: per_net_cap,
        total_cells: combined_min + 10,
        ..NetworkBudgets::streaming()
    };
    let streamed = measure_states_with_budgets(
        &two_cell,
        &[],
        &two_rules,
        &tech,
        125.0,
        &states,
        MeshSize::UNIT,
        3.0,
        streaming_budgets,
    )
    .expect("streaming measure_states must pass");
    assert_eq!(streamed, baseline);

    // Collecting with the same per-net cap fails on net b.
    let collecting_budgets = NetworkBudgets {
        net_cells: per_net_cap,
        total_cells: per_net_cap,
        ..NetworkBudgets::collecting()
    };
    let collect_err = measure_states_with_budgets(
        &two_cell,
        &[],
        &two_rules,
        &tech,
        125.0,
        &states,
        MeshSize::UNIT,
        3.0,
        collecting_budgets,
    );
    assert!(
        matches!(
            &collect_err,
            Err(Refused::Raised(Raised::Memory(msg)))
                if msg.contains("net b, layer m1") && msg.contains("(a, m1):")
        ),
        "{collect_err:?}"
    );

    // Streaming exceeding `total_cells` fails with top-3 contributors.
    let total_fail_budgets = NetworkBudgets {
        net_cells: per_net_cap,
        total_cells: combined_min - 1,
        ..NetworkBudgets::streaming()
    };
    let total_err = measure_states_with_budgets(
        &two_cell,
        &[],
        &two_rules,
        &tech,
        125.0,
        &states,
        MeshSize::UNIT,
        3.0,
        total_fail_budgets,
    );
    assert!(
        matches!(
            &total_err,
            Err(Refused::Raised(Raised::Memory(msg)))
                if msg.contains("net b, layer m1")
                    && msg.contains("cumulative cell-wide mesh limit")
                    && msg.contains("top (net, layer) contributors:")
                    && msg.contains("(a, m1):")
        ),
        "{total_err:?}"
    );

    // 2. `!held.is_empty()` shape-index bounds checks: cuts and wire shapes on later nets.
    let short_held = vec![("X1".to_string(), "n".to_string()); two_cell.shapes.len() - 1];
    let held_err = measure_states(
        &two_cell,
        &short_held,
        &two_rules,
        &tech,
        125.0,
        &states,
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
    // Also verify wire-shape index out-of-bounds when all cut indices fit in `held`.
    let mut wire_last_shapes = two_shapes.clone();
    wire_last_shapes.push(("m1", rect(2500, 2000, 5000, 2400), "b"));
    let wire_last_cell = cell_of(
        &wire_last_shapes,
        &[
            ("a", "m1", rect(4600, 0, 5000, 400)),
            ("b", "m1", rect(4600, 2000, 5000, 2400)),
        ],
    );
    let cuts_fit_wire_oob =
        vec![("X1".to_string(), "n".to_string()); wire_last_cell.shapes.len() - 1];
    let wire_err = measure_states(
        &wire_last_cell,
        &cuts_fit_wire_oob,
        &rules_of(&tech, &wire_last_cell),
        &tech,
        125.0,
        &states,
        MeshSize::UNIT,
        3.0,
    );
    assert!(
        matches!(
            &wire_err,
            Err(Refused::Raised(Raised::Index(words))) if words == "list index out of range"
        ),
        "{wire_err:?}"
    );
    let exact_held = vec![("X1".to_string(), "n".to_string()); two_cell.shapes.len()];
    measure_states(
        &two_cell,
        &exact_held,
        &two_rules,
        &tech,
        125.0,
        &states,
        MeshSize::UNIT,
        3.0,
    )
    .expect("exact held length must pass");

    // 3. `contactless` across states precedes `no_pin` across nets in exact order,
    //    and a quiet (< FLOOR) contacted net still registers its contact region.
    let mut prob_shapes = vec![("m1", rect(0, 0, 2000, 400), "a")];
    let pinless_a = prob_shapes.len() as i64;
    contacted(&mut prob_shapes, "a", rect(70, 70, 360, 360));
    prob_shapes.push(("m1", rect(0, 2000, 2000, 2400), "b"));
    let pinless_b = prob_shapes.len() as i64;
    contacted(&mut prob_shapes, "b", rect(70, 2070, 360, 2360));
    // Contactless diffusion regions on c and d.
    let loose_c = prob_shapes.len() as i64;
    prob_shapes.push(("diff", rect(0, 4000, 400, 4400), "c"));
    let loose_d = prob_shapes.len() as i64;
    prob_shapes.push(("diff", rect(0, 5000, 400, 5400), "d"));
    // Quiet contacted net z carrying 0 A (no pin): must not show up as contactless.
    prob_shapes.push(("m1", rect(0, 6000, 2000, 6400), "z"));
    let quiet_z = prob_shapes.len() as i64;
    contacted(&mut prob_shapes, "z", rect(70, 6070, 360, 6360));

    let prob_cell = cell_of(&prob_shapes, &[]);
    let prob_rules = rules_of(&tech, &prob_cell);
    let mut s0 = entering(
        None,
        &[
            (pinless_a, vec![1e-3]),
            (pinless_b, vec![2e-3]),
            (loose_c, vec![3e-3]),
            (loose_d, vec![4e-3]),
            (quiet_z, vec![0.0]),
        ],
    );
    s0.state = "s0".to_string();
    // Drop `quiet_z` from `s0.gross` so `contactless` would fail with
    // `Raised::Key(quiet_z)` if contact registration ever moved below the
    // quiet-net early return.
    s0.gross.remove(&quiet_z);
    let mut s1 = entering(
        None,
        &[
            (pinless_a, vec![5e-3]),
            (pinless_b, vec![6e-3]),
            (loose_c, vec![7e-3]),
            (loose_d, vec![8e-3]),
            (quiet_z, vec![0.0]),
        ],
    );
    s1.state = "s1".to_string();
    let (_, problems) = measure_entering(
        &prob_cell,
        &[],
        &prob_rules,
        &tech,
        125.0,
        &[s0, s1],
        MeshSize::UNIT,
        3.0,
    )
    .expect("problems reported");
    // Expected order:
    //   contactless: s0 (c, d), s1 (c, d)
    //   no_pin:      net a (s0, s1), net b (s0, s1)
    assert_eq!(problems.len(), 8, "{problems:#?}");
    assert!(
        problems[0].starts_with("s0:") && problems[0].contains("c's diff"),
        "{:?}",
        problems[0]
    );
    assert!(
        problems[1].starts_with("s0:") && problems[1].contains("d's diff"),
        "{:?}",
        problems[1]
    );
    assert!(
        problems[2].starts_with("s1:") && problems[2].contains("c's diff"),
        "{:?}",
        problems[2]
    );
    assert!(
        problems[3].starts_with("s1:") && problems[3].contains("d's diff"),
        "{:?}",
        problems[3]
    );
    assert!(
        problems[4].starts_with("s0:") && problems[4].contains("a's metal"),
        "{:?}",
        problems[4]
    );
    assert!(
        problems[5].starts_with("s1:") && problems[5].contains("a's metal"),
        "{:?}",
        problems[5]
    );
    assert!(
        problems[6].starts_with("s0:") && problems[6].contains("b's metal"),
        "{:?}",
        problems[6]
    );
    assert!(
        problems[7].starts_with("s1:") && problems[7].contains("b's metal"),
        "{:?}",
        problems[7]
    );
    assert!(
        problems.iter().all(|p| !p.contains("z's")),
        "quiet contacted net z must not appear in contactless problems: {problems:#?}"
    );
}

/// `sum_sparse` matches `signoff_numpy::sum` bit-for-bit across empty inputs,
/// rounding-order-sensitive inputs, `< 8`, `8..=128`, `> 128`, `BUFFER = 8192`,
/// `> 8192` (including empty intermediate buffer chunks), `-0.0` / omitted
/// `+0.0` lane interactions, signaling NaNs, and distinct NaN payloads at every
/// recursion depth and branch.
#[test]
fn sum_sparse_matches_numpy_sum_bit_for_bit() {
    let check = |len: usize, entries: &[(usize, f64)], label: &str| {
        let mut dense = vec![0.0f64; len];
        for &(pos, val) in entries {
            dense[pos] = val;
        }
        let expected = signoff_numpy::sum(&dense);
        let actual = sum_sparse(len, entries);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "{label}: len={len} expected={expected:?} (0x{:016x}) actual={actual:?} (0x{:016x})",
            expected.to_bits(),
            actual.to_bits()
        );
    };

    // Empty and all-zero slices yield +0.0.
    assert_eq!(sum_sparse(0, &[]).to_bits(), 0.0f64.to_bits());
    check(0, &[], "empty");
    check(1, &[], "len1 zero");
    check(16, &[], "len16 zero");
    check(20_000, &[], "len20000 zero");

    // Order-sensitive pairwise vs sequential witness: [0.5, 0..0, 2^-54, 2^-54].
    let ulp_half = 2.0f64.powi(-54);
    check(
        8,
        &[(0, 0.5), (6, ulp_half), (7, ulp_half)],
        "pairwise vs sequential",
    );
    assert_ne!(
        sum_sparse(8, &[(0, 0.5), (6, ulp_half), (7, ulp_half)]),
        0.5
    );

    // Signaling NaN and distinct quiet NaN payloads.
    let snan = f64::from_bits(0x7ff0_0000_0000_0001);
    let qnan = |tag: u64| f64::from_bits(0x7ff8_0000_0000_0000 | tag);

    // n < 8: -0.0, mixed signs, signaling NaN, two NaNs.
    for len in [1usize, 3, 7] {
        let all_neg_zero: Vec<(usize, f64)> = (0..len).map(|i| (i, -0.0)).collect();
        check(len, &all_neg_zero, "n<8 all -0.0");
        check(len, &[(0, -0.0)], "n<8 single -0.0");
        check(len, &[(len - 1, snan)], "n<8 snan");
        if len >= 3 {
            check(len, &[(0, qnan(1)), (2, qnan(2))], "n<8 two qnans");
        }
    }

    // 8 <= n <= 128: lane accumulation, omitted +0.0 rows with -0.0 and sNaN, tail remainder.
    for len in [8usize, 9, 16, 24, 65, 128] {
        let all_neg_zero: Vec<(usize, f64)> = (0..len).map(|i| (i, -0.0)).collect();
        check(len, &all_neg_zero, "8..=128 all -0.0");
        if len > 8 {
            check(len, &[(0, -0.0), (8, -0.0)], "8..=128 partial -0.0");
            check(len, &[(8, snan)], "8..=128 snan row 1");
            check(len, &[(len - 1, snan)], "8..=128 snan tail");
        } else {
            check(len, &[(0, -0.0), (7, -0.0)], "len=8 partial -0.0");
        }
        check(len, &[(0, snan)], "8..=128 snan lane 0");
        check(
            len,
            &[(0, 1.0), (3, 1e-16), (6, 1e-16), (len - 1, -1.0)],
            "8..=128 sparse finite",
        );
    }

    // Distinct NaN payloads across every lane-join pair at depths 0, 1, 2 (First & Second), 3.
    let pairs = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (4, 6), (0, 4)];
    for &(a, b) in &pairs {
        // depth 0 (Top): len = 16
        check(16, &[(a, qnan(10)), (b, qnan(20))], "depth 0 lane join");
        // depth 1 (First & Second): len = 256 (half = 128)
        check(
            256,
            &[(a, qnan(11)), (b, qnan(21))],
            "depth 1 first lane join",
        );
        check(
            256,
            &[(128 + a, qnan(12)), (128 + b, qnan(22))],
            "depth 1 second lane join",
        );
        // depth 2 (First & Second): len = 512 (quarters of 128)
        check(
            512,
            &[(a, qnan(13)), (b, qnan(23))],
            "depth 2 first lane join",
        );
        check(
            512,
            &[(128 + a, qnan(14)), (128 + b, qnan(24))],
            "depth 2 second lane join",
        );
        check(
            512,
            &[(256 + a, qnan(15)), (256 + b, qnan(25))],
            "depth 2 third lane join",
        );
        check(
            512,
            &[(384 + a, qnan(16)), (384 + b, qnan(26))],
            "depth 2 fourth lane join",
        );
        // depth 3: len = 1024 (eighths of 128)
        check(
            1024,
            &[(a, qnan(17)), (b, qnan(27))],
            "depth 3 first lane join",
        );
        check(
            1024,
            &[(128 + a, qnan(18)), (128 + b, qnan(28))],
            "depth 3 second lane join",
        );
    }

    // Cross-half NaN joins at recursion depths 0, 1, 2, 3, 4.
    for (len, pos_a, pos_b, tag) in [
        (256usize, 0usize, 128usize, "depth 0 cross-half"),
        (512, 0, 128, "depth 1 first cross-half"),
        (512, 256, 384, "depth 1 second cross-half"),
        (1024, 0, 128, "depth 2 cross-half"),
        (2048, 0, 128, "depth 3 cross-half"),
        (4096, 0, 128, "depth 4 cross-half"),
        (8192, 5, 4096 + 7, "BUFFER cross-half"),
        (8193, 5, 8192, "BUFFER+1 buffer-join Keep::Right"),
        (
            20_000,
            3,
            16_384 + 9,
            "multi-BUFFER empty middle chunk Keep::Right",
        ),
    ] {
        check(len, &[(pos_a, qnan(100)), (pos_b, qnan(200))], tag);
    }

    // Large lengths > 128, == 8192, > 8192 with sparse finite + non-finite values.
    for len in [129usize, 257, 1024, 8192, 8193, 20_000] {
        let mut entries = vec![
            (0, 1.0),
            (7, ulp_half),
            (127, -0.5),
            (128, 0.25),
            (len - 1, 1e-12),
        ];
        if len > 8192 {
            entries.push((8191, 2.0));
            entries.push((8192, -1.5));
        }
        entries.sort_by_key(|&(pos, _)| pos);
        entries.dedup_by_key(|(pos, _)| *pos);
        check(len, &entries, "large finite");
    }
    // Inf + (-Inf) producing X86_INVALID across omitted +0.0 rows.
    check(
        24,
        &[(0, f64::NEG_INFINITY), (16, f64::INFINITY)],
        "inf - inf sparse",
    );
}

/// `Feeds::of` accumulates duplicate `(node, region)` contacts in exact contact
/// order and retains every touched entry (including `0.0` and non-finite), while
/// `product()` and DC `no_pin` preserve `0.0 * non_finite -> NaN` on omitted
/// regions.
#[test]
fn sparse_feeds_duplicate_contacts_and_non_finite_fallbacks() {
    // Non-associative duplicate contacts on (node 0, region 10):
    // order (1e16, 1.0, -1e16) vs (1.0, 1e16, -1e16) yields different sums.
    let net_a = Network {
        contacts: vec![
            (
                10,
                vec![
                    (0, Amount::Float(1e16)),
                    (0, Amount::Float(1.0)),
                    (0, Amount::Float(-1e16)),
                    (1, Amount::Float(1.0)),
                ],
            ),
            // Region 11 has zero total -> non-finite share (0.0 / 0.0 = NaN),
            // and region 12 has an explicit 0.0 contact retained.
            (11, vec![(0, Amount::Float(0.0))]),
            (12, vec![(0, Amount::Float(0.0)), (1, Amount::Float(2.0))]),
        ],
        ..few(2, &[(0, 1)], 0)
    };
    let feeds_a = Feeds::of(&net_a);
    assert_eq!(feeds_a.nodes, [0, 1]);
    assert_eq!(feeds_a.regions, [10, 11, 12]);
    // Region 10 total = ((1e16 + 1.0) - 1e16) + 1.0 = 1.0;
    // shares for node 0 = ((0.0 + 1e16/1.0) + 1.0/1.0) + (-1e16/1.0) = 0.0 (retained!).
    let node0_r10 = feeds_a.node_shares[0]
        .iter()
        .find(|&&(k, _)| k == 0)
        .expect("touched (node 0, region 10) retained even when cancelling to 0.0")
        .1;
    assert_eq!(node0_r10, 0.0);
    // Region 11 retained as NaN.
    let node0_r11 = feeds_a.node_shares[0]
        .iter()
        .find(|&&(k, _)| k == 1)
        .expect("touched (node 0, region 11) retained")
        .1;
    assert!(node0_r11.is_nan());
    // Region 12 explicit 0.0 contact on node 0 retained.
    assert!(
        feeds_a.node_shares[0]
            .iter()
            .any(|&(k, s)| k == 2 && s == 0.0)
    );

    // Reversed contact order on region 10: (1.0, 1e16, -1e16) still preserves exact order.
    let net_b = Network {
        contacts: vec![(
            10,
            vec![
                (0, Amount::Float(1.0)),
                (0, Amount::Float(1e16)),
                (0, Amount::Float(-1e16)),
                (1, Amount::Float(1.0)),
            ],
        )],
        ..few(2, &[(0, 1)], 0)
    };
    let feeds_b = Feeds::of(&net_b);
    let expected_total = ((1.0_f64 + 1e16) + (-1e16)) + 1.0;
    let expected_share0 =
        ((0.0_f64 + 1.0 / expected_total) + 1e16 / expected_total) + (-1e16) / expected_total;
    assert_eq!(
        feeds_b.node_shares[0][0].1.to_bits(),
        expected_share0.to_bits()
    );

    // Non-finite fallback in `product()`: region 20 is omitted from node 0's
    // sparse row, so `0.0 * INFINITY` must produce `NaN`, not `0.0`.
    let feeds = Feeds::from_dense(
        vec![0, 1],
        vec![10, 20],
        vec![vec![1.0, 0.0], vec![0.0, 1.0]],
    );
    let out = product(&feeds, &[0, 1], |i, r| match (i, r) {
        (0, 10) => 2.0,
        (0, 20) => f64::INFINITY,
        (1, 10) => 3.0,
        (1, 20) => f64::NAN,
        _ => 0.0,
    });
    assert!(
        out[0][0].is_nan(),
        "0.0 * inf must propagate NaN: {:?}",
        out[0][0]
    );
    assert!(
        out[0][1].is_nan(),
        "0.0 * NaN must propagate NaN: {:?}",
        out[0][1]
    );
    assert_eq!(out[1][0], f64::INFINITY);
    assert!(out[1][1].is_nan());

    // DC `no_pin` `left_out` non-finite fallback on an omitted region.
    let mut state = entering(None, &[(10, vec![1e-3]), (20, vec![0.0])]);
    state.left_out.insert(20, vec![f64::INFINITY]);
    let states = [State::Held(&state)];
    let ats = Ats {
        states: &states,
        amperes: vec![
            state
                .amperes
                .iter()
                .map(|(r, v)| (*r, v.as_slice()))
                .collect(),
        ],
        dc: &[0],
        switching: &[],
    };
    let piece = Piece {
        feeds: &feeds,
        ons: &[0],
        here: &[0],
        share: &HashMap::from([(0, 1.0)]),
    };
    let dc_state = DcState {
        into: &[vec![1e-3], vec![0.0]],
        sizes: &[vec![1e-3], vec![0.0]],
        dc_here: &[0],
    };
    // Because node 0's `left_out` dot includes omitted region 20 (`0.0 * inf -> NaN`),
    // `unbalanced(&[1e-3], &[1e-3], &[NaN])` treats NaN tolerance as not exceeding -> `Ok(None)`.
    let probs = no_pin(&few(2, &[(0, 1)], 0), &piece, &ats, &dc_state, &[])
        .expect("dc no_pin with non-finite omitted left_out");
    assert!(probs.is_empty(), "{probs:?}");
}

/// Chunked solves: `kept.len() == 0`, `size == 0` all-grounded (`columns == 0`
/// and `columns > 0`), `-0.0` vs `+0.0` deduplication, forced `B = 1` and `B = 2`
/// with 5 kept columns, col-0 solution overflow vs col-1 NaN RHS error
/// precedence, and combined-budget chunk sizing.
#[test]
fn chunked_solves_edge_cases_validation_and_bit_parity() {
    // 1. Combined `rhs + Workspace + DC readout/recorder + fixed held` chunk sizing.
    assert_eq!(solve_chunk_width(1, 0, 0, 0, None).unwrap(), 0);
    assert_eq!(solve_chunk_width(100, 5, 0, 0, Some(1)).unwrap(), 1);
    assert_eq!(solve_chunk_width(100, 5, 0, 0, Some(2)).unwrap(), 2);
    assert_eq!(solve_chunk_width(100, 5, 0, 0, Some(10)).unwrap(), 5);
    // For size = 1_000_000: aligned = 1_000_000 (divisible by 64), per_col = 2 * 1_000_000 * 8 = 16 MB,
    // so 64 MiB / 16 MB = 4.
    assert_eq!(solve_chunk_width(1_000_000, 100, 0, 0, None).unwrap(), 4);
    // When 1 column exceeds budget, clamp to 1.
    assert_eq!(solve_chunk_width(10_000_000, 10, 0, 0, None).unwrap(), 1);
    // Small component alongside huge net-wide readout/recorder rows still bounds chunk width.
    assert_eq!(
        solve_chunk_width(10, 1_000, 500_000 * 3 * 8, 0, None).unwrap(),
        5
    );
    // Fixed live `held` scratch is deducted from `SOLVE_BUDGET_BYTES` before chunk sizing.
    assert_eq!(
        solve_chunk_width(
            838_848,
            10,
            (3 * 838_848 + 1) * 8,
            838_848 * std::mem::size_of::<(usize, usize)>(),
            None
        )
        .unwrap(),
        1
    );

    // 2. `size == 0` (all-grounded component) with columns == 0 and columns > 0,
    //    and zero feed evaluations on all-grounded / selected component subsets.
    let net_2 = few(2, &[(0, 1)], 0);
    let solved_grounded =
        Solved::of(&net_2, &[0, 1], &[true, true], &[0, 1], &[1.0]).expect("all-grounded piece");
    assert_eq!(solved_grounded.size(), 0);
    let grounded_calls = std::cell::Cell::new(0usize);
    let grounded_dedup =
        solved_grounded.deduplicate_selected_columns(&[0, 1], &[0, 1], 10, |_, _| {
            grounded_calls.set(grounded_calls.get() + 1);
            1.0
        });
    assert_eq!(grounded_dedup.kept, [0]);
    assert_eq!(grounded_dedup.inverse, vec![0; 10]);
    assert_eq!(
        grounded_calls.get(),
        0,
        "all-grounded component must not scan feeds per column"
    );
    // Component-local `selected` slice only touches unknown feeds on that component.
    let net_disjoint = few(4, &[(0, 1), (2, 3)], 0);
    let solved_first = Solved::of(
        &net_disjoint,
        &[0, 1],
        &[true, true, false, false],
        &[1],
        &[2.0, 2.0],
    )
    .expect("first component");
    let net_nodes = [0i64, 1, 2, 3];
    let selected_calls = std::cell::Cell::new(0usize);
    let selected_dedup =
        solved_first.deduplicate_selected_columns(&net_nodes, &[0, 1], 4, |n, c| {
            assert_eq!(
                n, 0,
                "must only sample unknown component-local feed 0, got feed {n}"
            );
            selected_calls.set(selected_calls.get() + 1);
            [1.0, 2.0, 1.0, 3.0][c]
        });
    assert_eq!(selected_dedup.kept, [0, 1, 3]);
    assert_eq!(selected_dedup.inverse, [0, 1, 0, 2]);
    // 4 fingerprint probes + 2 exact-match probes for duplicate col 2 == rep col 0.
    assert_eq!(selected_calls.get(), 6);
    solved_first
        .solve_chunks_columns(
            &selected_dedup,
            |n, c| {
                assert_eq!(n, 0);
                [1.0, 2.0, 1.0, 3.0][c]
            },
            0,
            Some(2),
            |_, _| Ok::<(), solve::Error>(()),
        )
        .expect("selected chunk solve");
    let empty_pot = solved_grounded
        .potentials(&[0, 1], &[vec![], vec![]])
        .expect("size == 0, columns == 0");
    assert!(empty_pot.kept.is_empty());
    assert!(empty_pot.inverse.is_empty());
    assert!(empty_pot.right.is_empty());
    let nonempty_pot = solved_grounded
        .potentials(&[0, 1], &[vec![1.0, 2.0, 3.0], vec![4.0, 5.0, 6.0]])
        .expect("size == 0, columns > 0");
    assert_eq!(nonempty_pot.kept, [0]);
    assert_eq!(nonempty_pot.inverse, [0, 0, 0]);
    assert!(nonempty_pot.right.is_empty());
    let (cuts, sections) = solved_grounded.read(&nonempty_pot);
    assert!(cuts.is_empty() && sections.is_empty());

    // 3. `kept.len() == 0`, `-0.0` vs `+0.0` dedup preservation, forced B=1 & B=2 with 5 kept cols.
    let solved = Solved::of(&net_2, &[0, 1], &[true, true], &[1], &[2.0]).expect("1 unknown");
    assert_eq!(solved.size(), 1);
    let zero_cols = solved.potentials(&[0], &[vec![]]).expect("kept.len() == 0");
    assert!(zero_cols.kept.is_empty());
    assert!(zero_cols.inverse.is_empty());

    // `-0.0` and `+0.0` must stay distinct in both `deduplicate_columns` and `deduplicate_sparse`.
    let neg_zero_dedup = solved.deduplicate_columns(&[0], 3, |_, c| match c {
        0 => 0.0,
        1 => -0.0,
        _ => 0.0,
    });
    assert_eq!(neg_zero_dedup.kept, [0, 1]);
    assert_eq!(neg_zero_dedup.inverse, [0, 1, 0]);
    let sparse_neg_zero = solved.deduplicate_sparse(&[0], 3, |c| match c {
        0 => &[(0, 0.0)],
        1 => &[(0, -0.0)],
        _ => &[],
    });
    assert_eq!(sparse_neg_zero.kept, [0, 1]);
    assert_eq!(sparse_neg_zero.inverse, [0, 1, 0]);

    // Distinct `NaN` payloads stay distinct while identical payloads deduplicate.
    let nan_a = f64::from_bits(0x7ff8_0000_0000_0001);
    let nan_b = f64::from_bits(0x7ff8_0000_0000_0002);
    let nan_dedup = solved.deduplicate_columns(&[0], 3, |_, c| match c {
        0 => nan_a,
        1 => nan_b,
        _ => nan_a,
    });
    assert_eq!(nan_dedup.kept, [0, 1]);
    assert_eq!(nan_dedup.inverse, [0, 1, 0]);
    let nan_cols = [[(0, nan_a)], [(0, nan_b)], [(0, nan_a)]];
    let sparse_nan = solved.deduplicate_sparse(&[0], 3, |c| &nan_cols[c]);
    assert_eq!(sparse_nan.kept, [0, 1]);
    assert_eq!(sparse_nan.inverse, [0, 1, 0]);

    // Unsorted / duplicate feed nodes and sparse entries keep the last write per
    // unknown row (including overwriting with `+0.0` or overwriting a `NaN`) and
    // solve identically without copying column vectors.
    let net_3 = few(3, &[(0, 1), (1, 2)], 0);
    let solved_3 =
        Solved::of(&net_3, &[0, 1, 2], &[true, true, true], &[2], &[2.0, 2.0]).expect("2 unknowns");
    let dup_nodes = [1i64, 0, 1];
    let dup_entering = vec![
        vec![f64::NAN, 9.0, 5.0],
        vec![3.0, 3.0, 4.0],
        vec![0.0, 0.0, 2.0],
    ];
    let dup_pot = solved_3
        .potentials_with_chunk(&dup_nodes, &dup_entering, Some(1))
        .expect("later overwrite clears earlier NaN");
    assert_eq!(dup_pot.kept, [0, 2]);
    assert_eq!(dup_pot.inverse, [0, 0, 1]);
    let canon_pot = solved_3
        .potentials_with_chunk(&[0, 1], &[vec![3.0, 4.0], vec![0.0, 2.0]], None)
        .expect("canonical 2 unknowns");
    assert_eq!(
        dup_pot
            .right
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        canon_pot
            .right
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
    let sparse_cols_unsorted: Vec<Vec<(usize, f64)>> = vec![
        vec![(0, f64::NAN), (1, 3.0), (0, 0.0)],
        vec![(1, 3.0)],
        vec![(0, 2.0), (1, 4.0)],
    ];
    let sparse_unsorted_dedup =
        solved_3.deduplicate_sparse(&dup_nodes, 3, |c| sparse_cols_unsorted[c].as_slice());
    assert_eq!(sparse_unsorted_dedup.kept, [0, 2]);
    assert_eq!(sparse_unsorted_dedup.inverse, [0, 0, 1]);
    let mut sparse_got = Vec::new();
    solved_3
        .solve_chunks_sparse(
            &sparse_unsorted_dedup,
            &dup_nodes,
            |c| sparse_cols_unsorted[c].as_slice(),
            Some(1),
            |_, chunk| -> Result<(), solve::Error> {
                sparse_got.extend_from_slice(chunk);
                Ok(())
            },
        )
        .expect("unsorted sparse solve");
    assert_eq!(
        sparse_got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        canon_pot
            .right
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );

    // 5 distinct kept columns across B = 1 and B = 2 match unchunked bit-for-bit.
    let five = vec![vec![1.0, 2.0, 1.0, 3.0, 4.0, 5.0, 3.0]];
    let full = solved
        .potentials_with_chunk(&[0], &five, None)
        .expect("full");
    assert_eq!(full.kept.len(), 5);
    for b in [1usize, 2] {
        let chunked = solved
            .potentials_with_chunk(&[0], &five, Some(b))
            .expect("chunked");
        assert_eq!(chunked.kept, full.kept);
        assert_eq!(chunked.inverse, full.inverse);
        assert_eq!(
            chunked
                .right
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>(),
            full.right.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
    }

    // 4. Col-0 solution overflow vs col-1 NaN RHS with forced B = 1:
    //    pre-solve validation MUST report col-1 NaN RHS, NOT col-0 solution overflow!
    let tiny_g =
        Solved::of(&net_2, &[0, 1], &[true, true], &[1], &[1e-200]).expect("tiny conductance");
    let rhs = vec![vec![1e200, f64::NAN]];
    let err_full = tiny_g
        .potentials_with_chunk(&[0], &rhs, None)
        .err()
        .expect("must refuse NaN RHS");
    let err_b1 = tiny_g
        .potentials_with_chunk(&[0], &rhs, Some(1))
        .err()
        .expect("forced B=1 must refuse NaN RHS before col-0 overflow");
    assert_eq!(err_b1, err_full);
    assert!(
        matches!(&err_b1, solve::Error::NotFinite(msg) if msg == "right-hand side 1's value 0 is NaN"),
        "expected col-1 NaN RHS error before col-0 overflow, got {err_b1:?}"
    );

    // 5. Full `measure_states_with_options` with forced B = 1 and B = 2 across
    //    5+ DC states and switching periods matches default bit-for-bit, plus
    //    an all-grounded net (pin covering the whole single-cell wire).
    let tech = Tech::new(gf180()).expect("gf180mcuD");
    let cell = Sketch::wired(
        &[rect(0, 0, 400, 400), rect(0, 0, 10000, 400)],
        &[rect(9600, 0, 10000, 400)],
    )
    .cell();
    let rules = rules_of(&tech, &cell);
    let mut held_states: Vec<Entering> = (1..=6)
        .map(|k| {
            let mut s = entering(None, &[(0, vec![k as f64 * 0.2 * MA])]);
            s.state = format!("dc{k}");
            s
        })
        .collect();
    let times = vec![0.0, 1e-9, 2e-9];
    let mut sw = entering(Some(times), &[(0, vec![0.5 * MA, -0.5 * MA, 0.5 * MA])]);
    sw.state = "sw".to_string();
    held_states.push(sw);
    let refs: Vec<State<'_>> = held_states.iter().map(State::Held).collect();
    let baseline = measure_states_with_options(
        &cell,
        &[],
        &rules,
        &tech,
        125.0,
        &refs,
        MeshSize::UNIT,
        3.0,
        NetworkBudgets::streaming(),
        SolveOptions::default(),
    )
    .expect("baseline");
    for b in [1usize, 2] {
        let got = measure_states_with_options(
            &cell,
            &[],
            &rules,
            &tech,
            125.0,
            &refs,
            MeshSize::UNIT,
            3.0,
            NetworkBudgets::streaming(),
            SolveOptions {
                solve_chunk: Some(b),
                response_tile: None,
            },
        )
        .expect("chunked measure_states");
        assert_eq!(got, baseline, "B={b} must match default bit-for-bit");
    }

    // All-grounded exit (`size == 0` in `measure_states` on both DC and switching):
    // two stacked metal pads joined by a full-coverage via with one pin on each
    // layer so "every pin joined, at its middle" grounds every node in the
    // component while keeping an edge (`network.a` non-empty).
    let grounded_cell = Cell {
        shapes: vec![
            crate::Shape {
                layer: "m1".into(),
                rect: rect(0, 0, 230, 230),
                net: "a".into(),
            },
            crate::Shape {
                layer: "via1".into(),
                rect: rect(0, 0, 230, 230),
                net: "a".into(),
            },
            crate::Shape {
                layer: "m2".into(),
                rect: rect(0, 0, 230, 230),
                net: "a".into(),
            },
        ],
        pins: vec![
            crate::Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: rect(0, 0, 230, 230),
            },
            crate::Pin {
                net: "a".into(),
                layer: "m2".into(),
                rect: rect(0, 0, 230, 230),
            },
        ],
        faces: vec![crate::Face {
            key: 10,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 230, 230),
        }],
    };
    let grounded_rules = rules_of(&tech, &grounded_cell);
    let grounded_net = network_of(&grounded_cell, "a");
    let grounded_comp = components(&grounded_net);
    assert_eq!(grounded_comp.len(), 1);
    assert_eq!(grounded_comp[0].len(), 2);
    assert!(!grounded_net.a.is_empty());
    let grounded_member = vec![true; grounded_net.nodes];
    let grounded_exits = exits(&grounded_net, &grounded_member).expect("exits");
    let g_typ = conductances(&grounded_net, &tech, Resistances::Typical, None).expect("g");
    let exit0_nodes: Vec<usize> = grounded_exits[0]
        .nodes
        .iter()
        .map(|&n| n as usize)
        .collect();
    let solved0 = Solved::of(
        &grounded_net,
        &grounded_comp[0],
        &grounded_member,
        &exit0_nodes,
        &g_typ,
    )
    .expect("all-grounded exit 0");
    assert_eq!(solved0.size(), 0, "exit 0 must be all-grounded (size == 0)");
    let one_dc = entering(None, &[(10, vec![MA])]);
    let one_sw = entering(Some(vec![0.0, 1e-9, 2e-9]), &[(10, vec![MA, -MA, MA])]);
    let (grounded_nets, grounded_probs) = measure_entering(
        &grounded_cell,
        &[],
        &grounded_rules,
        &tech,
        125.0,
        &[one_dc, one_sw],
        MeshSize::UNIT,
        3.0,
    )
    .expect("all-grounded exit in measure_states");
    assert!(grounded_probs.is_empty());
    assert_eq!(grounded_nets.len(), 1);
}

/// Default `Derive::amperes_flat` and `wave_currents_only` preserve missing
/// `gross`, length-1 broadcast `gross`, invalid `gross` length refusal, and
/// exact `regions() -> times() -> amperes -> gross` error precedence.
#[test]
fn wave_currents_only_and_derive_amperes_flat_semantics() {
    struct MockDerive {
        points: usize,
        times_res: Result<Vec<f64>, Raised>,
        regions_res: Result<Derived, Raised>,
    }
    impl Derive for MockDerive {
        fn state(&self) -> &str {
            "act"
        }
        fn condition(&self) -> &str {
            "tt"
        }
        fn points(&self) -> usize {
            self.points
        }
        fn times(&self) -> Result<Vec<f64>, Raised> {
            self.times_res.clone()
        }
        fn entered(&self) -> &[i64] {
            &[10, 11]
        }
        fn regions(&self, _: &[i64]) -> Result<Derived, Raised> {
            self.regions_res.clone()
        }
        fn key(&self) -> usize {
            1
        }
    }

    let call_derived =
        |mock: &MockDerive, regions: &[i64]| -> Result<(Vec<f64>, Vec<f64>), Raised> {
            let states = [State::Derived(mock)];
            let ats = Ats {
                states: &states,
                amperes: vec![HashMap::new()],
                dc: &[],
                switching: &[0],
            };
            wave_currents_only(&ats, 0, regions).map(|(t, flat)| (t.into_owned(), flat))
        };

    // 1. Missing `gross` and length-1 broadcast `gross` succeed on both Derived and Held.
    let ok_mock = MockDerive {
        points: 3,
        times_res: Ok(vec![0.0, 1.0, 2.0]),
        regions_res: Ok(Derived {
            amperes: vec![Some(vec![1.0, 2.0, 3.0]), Some(vec![4.0])],
            gross: vec![None, Some(vec![4.0])],
            left_out: vec![None, None],
        }),
    };
    let (t, flat) = call_derived(&ok_mock, &[10, 11]).expect("derived ok");
    assert_eq!(&*t, &[0.0, 1.0, 2.0]);
    assert_eq!(flat, vec![1.0, 2.0, 3.0, 4.0, 4.0, 4.0]);

    let held_ok = Entering {
        state: "act".to_string(),
        condition: "tt".to_string(),
        times: Some(vec![0.0, 1.0, 2.0]),
        amperes: [(10, vec![1.0, 2.0, 3.0]), (11, vec![4.0])]
            .into_iter()
            .collect(),
        gross: [(11, vec![4.0])].into_iter().collect(),
        left_out: HashMap::new(),
    };
    let held_states = [State::Held(&held_ok)];
    let held_ats = Ats {
        states: &held_states,
        amperes: vec![
            held_ok
                .amperes
                .iter()
                .map(|(r, v)| (*r, v.as_slice()))
                .collect(),
        ],
        dc: &[],
        switching: &[0],
    };
    let (ht, hflat) = wave_currents_only(&held_ats, 0, &[10, 11]).expect("held ok");
    assert_eq!(&*ht, &[0.0, 1.0, 2.0]);
    assert_eq!(hflat, flat);

    // 2. Invalid `gross` length refuses on both Derived and Held.
    let bad_gross_mock = MockDerive {
        points: 3,
        times_res: Ok(vec![0.0, 1.0, 2.0]),
        regions_res: Ok(Derived {
            amperes: vec![Some(vec![1.0, 2.0, 3.0]), None],
            gross: vec![Some(vec![1.0, 2.0]), None],
            left_out: vec![None, None],
        }),
    };
    let err_d = call_derived(&bad_gross_mock, &[10, 11]).expect_err("derived bad gross");
    assert!(
        matches!(&err_d, Raised::Value(msg) if msg.contains("(2,)") && msg.contains("(3,)")),
        "{err_d:?}"
    );
    let mut held_bad_gross = held_ok.clone();
    held_bad_gross.gross.insert(10, vec![1.0, 2.0]);
    let hs = [State::Held(&held_bad_gross)];
    let hats = Ats {
        states: &hs,
        amperes: vec![
            held_bad_gross
                .amperes
                .iter()
                .map(|(r, v)| (*r, v.as_slice()))
                .collect(),
        ],
        dc: &[],
        switching: &[0],
    };
    let err_h = wave_currents_only(&hats, 0, &[10, 11]).expect_err("held bad gross");
    assert_eq!(err_h, err_d);

    // 3. `times()` error takes precedence over bad `amperes` row length, while
    //    `regions()` error takes precedence over `times()` error.
    let times_before_amp = MockDerive {
        points: 3,
        times_res: Err(Raised::Value("times failed first".to_string())),
        regions_res: Ok(Derived {
            amperes: vec![Some(vec![1.0, 2.0])],
            gross: vec![None],
            left_out: vec![None],
        }),
    };
    assert_eq!(
        call_derived(&times_before_amp, &[10]),
        Err(Raised::Value("times failed first".to_string()))
    );
    let regions_before_times = MockDerive {
        points: 3,
        times_res: Err(Raised::Value("times failed".to_string())),
        regions_res: Err(Raised::Value("regions failed first".to_string())),
    };
    assert_eq!(
        call_derived(&regions_before_times, &[10]),
        Err(Raised::Value("regions failed first".to_string()))
    );
}

/// Bounded streaming `no_pin`: validates ALL of `&feeds.regions` (including
/// unattached regions past `NO_PIN_CHUNK = 16`) on both `Held` and `Derived`,
/// propagates `share * 0.0 -> NaN` when `left_out` is `None` for non-finite
/// shares, and enforces exact `left_out` broadcast length rules.
#[test]
fn streaming_no_pin_validation_scope_and_edge_cases() {
    // 20 regions (spanning 2 `NO_PIN_CHUNK = 16` chunks); piece only attaches region 0.
    let n_regions = 20usize;
    let regions: Vec<i64> = (0..n_regions as i64).collect();
    let mut dense = vec![vec![0.0; n_regions]; 2];
    dense[0][0] = 1.0;
    dense[1][1..].fill(1.0);
    let feeds = Feeds::from_dense(vec![0, 1], regions.clone(), dense);
    let net = few(2, &[(0, 1)], 0);
    let sw = Switching {
        i: 0,
        points: 3,
        carried: Ok((1e-3, 1e-3)),
        switched: vec![true; n_regions],
    };
    let dc_empty = DcState {
        into: &[],
        sizes: &[],
        dc_here: &[],
    };
    let piece = Piece {
        feeds: &feeds,
        ons: &[0],
        here: &[0],
        share: &HashMap::from([(0, 1.0)]),
    };

    // 1. Held: unattached region 18 (> NO_PIN_CHUNK) with invalid `gross` length MUST fail!
    let mut held_bad = Entering {
        state: "act".to_string(),
        condition: "tt".to_string(),
        times: Some(vec![0.0, 1.0, 2.0]),
        amperes: [(0, vec![1e-3, 1e-3, 1e-3])].into_iter().collect(),
        gross: [(0, vec![1e-3, 1e-3, 1e-3]), (18, vec![1.0, 2.0])]
            .into_iter()
            .collect(),
        left_out: HashMap::new(),
    };
    let hs = [State::Held(&held_bad)];
    let hats = Ats {
        states: &hs,
        amperes: vec![
            held_bad
                .amperes
                .iter()
                .map(|(r, v)| (*r, v.as_slice()))
                .collect(),
        ],
        dc: &[],
        switching: &[0],
    };
    let err_held_gross =
        no_pin(&net, &piece, &hats, &dc_empty, &[&sw]).expect_err("unattached gross must fail");
    assert!(
        matches!(&err_held_gross, Raised::Value(msg) if msg.contains("(2,)") && msg.contains("(3,)")),
        "{err_held_gross:?}"
    );
    // Also test unattached region 18 with invalid `amperes` length.
    held_bad.gross.remove(&18);
    held_bad.amperes.push((18, vec![1.0, 2.0]));
    let hs2 = [State::Held(&held_bad)];
    let hats2 = Ats {
        states: &hs2,
        amperes: vec![
            held_bad
                .amperes
                .iter()
                .map(|(r, v)| (*r, v.as_slice()))
                .collect(),
        ],
        dc: &[],
        switching: &[0],
    };
    let err_held_amp =
        no_pin(&net, &piece, &hats2, &dc_empty, &[&sw]).expect_err("unattached amp must fail");
    assert_eq!(err_held_amp, err_held_gross);

    // 2. Derived: unattached region 18 (in 2nd `NO_PIN_CHUNK` chunk) with invalid
    //    `gross` or `amperes` length MUST fail identically!
    struct ChunkedMock {
        bad_amp_region: Option<i64>,
        bad_gross_region: Option<i64>,
        bad_lo_region: Option<i64>,
        lo_len1_region: Option<i64>,
    }
    impl Derive for ChunkedMock {
        fn state(&self) -> &str {
            "act"
        }
        fn condition(&self) -> &str {
            "tt"
        }
        fn points(&self) -> usize {
            3
        }
        fn times(&self) -> Result<Vec<f64>, Raised> {
            Ok(vec![0.0, 1.0, 2.0])
        }
        fn entered(&self) -> &[i64] {
            &[0]
        }
        fn regions(&self, regs: &[i64]) -> Result<Derived, Raised> {
            assert!(
                regs.len() <= NO_PIN_CHUNK,
                "no_pin must stream in chunks <= {NO_PIN_CHUNK}, got {}",
                regs.len()
            );
            let amperes = regs
                .iter()
                .map(|&r| {
                    if self.bad_amp_region == Some(r) {
                        Some(vec![1.0, 2.0])
                    } else if r == 0 {
                        Some(vec![1e-3, 1e-3, 1e-3])
                    } else {
                        None
                    }
                })
                .collect();
            let gross = regs
                .iter()
                .map(|&r| {
                    if self.bad_gross_region == Some(r) {
                        Some(vec![1.0, 2.0])
                    } else if r == 0 {
                        Some(vec![1e-3, 1e-3, 1e-3])
                    } else {
                        None
                    }
                })
                .collect();
            let left_out = regs
                .iter()
                .map(|&r| {
                    if self.bad_lo_region == Some(r) {
                        Some(vec![1.0, 2.0])
                    } else if self.lo_len1_region == Some(r) {
                        Some(vec![1e-3])
                    } else {
                        None
                    }
                })
                .collect();
            Ok(Derived {
                amperes,
                gross,
                left_out,
            })
        }
        fn key(&self) -> usize {
            7
        }
    }

    let run_derived = |mock: &ChunkedMock, p: &Piece<'_>| {
        let states = [State::Derived(mock)];
        let ats = Ats {
            states: &states,
            amperes: vec![HashMap::new()],
            dc: &[],
            switching: &[0],
        };
        no_pin(&net, p, &ats, &dc_empty, &[&sw])
    };
    let derived_bad_gross = ChunkedMock {
        bad_amp_region: None,
        bad_gross_region: Some(18),
        bad_lo_region: None,
        lo_len1_region: None,
    };
    assert_eq!(
        run_derived(&derived_bad_gross, &piece),
        Err(err_held_gross.clone())
    );
    let derived_bad_amp = ChunkedMock {
        bad_amp_region: Some(18),
        bad_gross_region: None,
        bad_lo_region: None,
        lo_len1_region: None,
    };
    assert_eq!(run_derived(&derived_bad_amp, &piece), Err(err_held_amp));

    // 3. Mismatched `left_out` length on attached region 0 fails with exact broadcast error;
    //    length-1 broadcast `left_out` covering the imbalance clears the problem.
    let derived_bad_lo = ChunkedMock {
        bad_amp_region: None,
        bad_gross_region: None,
        bad_lo_region: Some(0),
        lo_len1_region: None,
    };
    let err_lo = run_derived(&derived_bad_lo, &piece).expect_err("mismatched left_out");
    assert_eq!(
        err_lo,
        Raised::Value(
            "operands could not be broadcast together with shapes (3,) (2,) ".to_string()
        )
    );
    let derived_len1_lo = ChunkedMock {
        bad_amp_region: None,
        bad_gross_region: None,
        bad_lo_region: None,
        lo_len1_region: Some(0),
    };
    assert!(
        run_derived(&derived_len1_lo, &piece)
            .expect("length-1 broadcast left_out")
            .is_empty()
    );

    // 4. Non-finite share × missing `left_out` (`None`) propagates `NaN` in O(1).
    let mut lo_acc = vec![0.0; 3];
    accum_weighted(&mut lo_acc, f64::INFINITY, None, 3);
    assert!(lo_acc.iter().all(|v| v.is_nan()), "{lo_acc:?}");
    let inf_share_map = HashMap::from([(0, f64::INFINITY)]);
    let inf_piece = Piece {
        feeds: &feeds,
        ons: &[0],
        here: &[0],
        share: &inf_share_map,
    };
    let derived_ok = ChunkedMock {
        bad_amp_region: None,
        bad_gross_region: None,
        bad_lo_region: None,
        lo_len1_region: None,
    };
    let inf_probs = run_derived(&derived_ok, &inf_piece).expect("inf share x missing left_out");
    assert!(inf_probs.is_empty(), "{inf_probs:?}");
}

/// Concatenated 4-row-aligned response tiling (`T = 4` with `n_sec % 4 != 0`
/// and cuts present) matches untiled switching results bit-for-bit, and
/// `response_bytes_per_row` / `response_tile_rows` account for
/// `2 * FIGURES * n_act` output-figure buffers on high-activity low-region nets.
#[test]
fn response_tiling_aligned_bit_parity_and_output_figure_sizing() {
    // 1. Output-figure-aware sizing: `n_act == 1` is governed by recording's
    //    `(n_act + 2) * FIGURES` peak (`found` + `record_range`'s `current` & `limit`),
    //    while `n_act >= 2` is governed by integration's `2 * FIGURES * n_act` peak.
    assert_eq!(response_bytes_per_row(1, 1), (1 + 3 * FIGURES) * 8);
    assert_eq!(response_bytes_per_row(1, 2), (1 + 4 * FIGURES) * 8);
    assert_eq!(response_bytes_per_row(1, 100), (1 + 2 * FIGURES * 100) * 8);
    let tile_single_act = response_tile_rows(10_000_000, 1, 1, None);
    assert_eq!(tile_single_act % 4, 0);
    assert!(tile_single_act * response_bytes_per_row(1, 1) <= RESPONSE_BUDGET_BYTES);
    let tile_hi_act = response_tile_rows(1_000_000, 1, 100, None);
    assert_eq!(tile_hi_act % 4, 0);
    assert!(tile_hi_act >= 4);
    assert!(tile_hi_act < 1_000_000);
    assert!(tile_hi_act * response_bytes_per_row(1, 100) <= RESPONSE_BUDGET_BYTES);
    // Floor to 4 when even 4 rows exceed budget (or total_rows when total_rows < 4).
    assert_eq!(response_tile_rows(100, 10_000_000, 1, None), 4);
    assert_eq!(response_tile_rows(3, 10_000_000, 1, None), 3);
    assert_eq!(response_tile_rows(0, 10, 5, None), 0);

    // 2. Switching net with `n_sec % 4 != 0` AND cuts present: forced `T = 4`
    //    tiling matches untiled results bit-for-bit across both single-period
    //    and multi-period switching runs.
    let tech = Tech::new(gf180()).expect("gf180mcuD");
    let mut cell = Sketch::wired(
        &[rect(0, 0, 400, 400), rect(0, 0, 12000, 400)],
        &[rect(11600, 0, 12000, 400)],
    )
    .cell();
    // Pick a wire length whose section count is not a multiple of 4 (adjusting
    // if needed so the test genuinely exercises a straddling section/cut tile!).
    let mut net = network_of(&cell, "a");
    for len in [12400i64, 12230, 12630, 12860] {
        if !net.sections.len().is_multiple_of(4) {
            break;
        }
        cell = Sketch::wired(
            &[rect(0, 0, 400, 400), rect(0, 0, len, 400)],
            &[rect(len - 400, 0, len, 400)],
        )
        .cell();
        net = network_of(&cell, "a");
    }
    assert_ne!(
        net.sections.len() % 4,
        0,
        "test fixture must have n_sec % 4 != 0, got {}",
        net.sections.len()
    );
    assert!(!net.cuts.is_empty(), "test fixture must have cuts");
    let rules = rules_of(&tech, &cell);
    let times = vec![0.0, 1e-9, 2e-9, 3e-9];
    let mut p1 = entering(
        Some(times.clone()),
        &[(0, vec![MA, -0.5 * MA, 1.5 * MA, MA])],
    );
    p1.state = "act1".to_string();
    let mut p2 = entering(Some(times), &[(0, vec![-MA, 2.0 * MA, -0.25 * MA, -MA])]);
    p2.state = "act2".to_string();

    for states_vec in [
        vec![State::Held(&p1)],
        vec![State::Held(&p1), State::Held(&p2)],
    ] {
        let baseline = measure_states_with_options(
            &cell,
            &[],
            &rules,
            &tech,
            125.0,
            &states_vec,
            MeshSize::UNIT,
            3.0,
            NetworkBudgets::streaming(),
            SolveOptions::default(),
        )
        .expect("untiled baseline");
        for solve_chunk in [None, Some(1)] {
            let tiled = measure_states_with_options(
                &cell,
                &[],
                &rules,
                &tech,
                125.0,
                &states_vec,
                MeshSize::UNIT,
                3.0,
                NetworkBudgets::streaming(),
                SolveOptions {
                    solve_chunk,
                    response_tile: Some(4),
                },
            )
            .expect("T=4 tiled");
            assert_eq!(
                tiled, baseline,
                "T=4 solve_chunk={solve_chunk:?} must match bit-for-bit"
            );
        }
    }
}

/// Longitudinal-sweep wire grouping matches the brute-force `covered()` oracle
/// across C-shapes, abutting rectangles, nested equal-`at` spans, and 200
/// randomized multi-axis cases, while staying subquadratic on combs with many
/// disjoint teeth, disconnected islands, staggered stubbed spines, and
/// alternating checkerboards, and refusing cleanly when `op_budget` expires.
#[test]
fn over_limit_wire_grouping_handles_many_disjoint_teeth_islands_stubbed_spine_and_c_shapes() {
    let brute_wires = |rects: &[Rect], sections: &[Section]| -> Vec<Vec<usize>> {
        let mut sets = Sets::default();
        for _ in sections {
            sets.add();
        }
        let mut index = Index::default();
        for (k, r) in rects.iter().enumerate() {
            index.add(k, r).expect("index add");
        }
        for axis in [Axis::X, Axis::Y] {
            let on: Vec<(usize, f64, i64, i64)> = (0..sections.len())
                .filter_map(|i| match sections[i].span {
                    Span::Axis {
                        axis: a,
                        at,
                        low,
                        high,
                    } if a == axis && high > low => Some((i, at, low, high)),
                    _ => None,
                })
                .collect();
            for a in 0..on.len() {
                for b in (a + 1)..on.len() {
                    let (i, at_i, low_i, high_i) = on[a];
                    let (j, at_j, low_j, high_j) = on[b];
                    let (low, high) = (low_i.max(low_j), high_i.min(high_j));
                    if high <= low {
                        continue;
                    }
                    let (first, last) = if at_i <= at_j {
                        (at_i, at_j)
                    } else {
                        (at_j, at_i)
                    };
                    let strip = Strip {
                        axis,
                        first,
                        last,
                        low,
                        high,
                    };
                    if covered(rects, &index, &strip) {
                        sets.union(i, j);
                    }
                }
            }
        }
        let mut order = Vec::new();
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in 0..sections.len() {
            let root = sets.find(i);
            groups
                .entry(root)
                .or_insert_with(|| {
                    order.push(root);
                    Vec::new()
                })
                .push(i);
        }
        order
            .into_iter()
            .map(|r| groups.remove(&r).unwrap_or_default())
            .collect()
    };

    let run_sweep = |rects: &[Rect], sections: Vec<Section>| -> Vec<Vec<usize>> {
        let cell = Cell {
            shapes: rects
                .iter()
                .map(|&r| crate::Shape {
                    layer: "m1".into(),
                    rect: r,
                    net: "a".into(),
                })
                .collect(),
            pins: Vec::new(),
            faces: Vec::new(),
        };
        let net = Network {
            net: "a".to_string(),
            shapes: vec![("m1".to_string(), (0..rects.len()).collect())],
            sections,
            ..Default::default()
        };
        let ks: Vec<usize> = (0..net.sections.len()).collect();
        let drawn = Drawn::of(&net, &cell, &[]);
        wires(&net, &ks, &drawn).expect("wires")
    };

    let ax = |axis: Axis, at: f64, low: i64, high: i64| Section {
        layer: "m1".to_string(),
        span: Span::Axis {
            axis,
            at,
            low,
            high,
        },
        exact_at: None,
    };

    // 1. C-shape with interior hole, abutting rectangles, and nested equal-`at` spans.
    let c_rects = vec![
        rect(0, 0, 10, 10),
        rect(10, 0, 20, 2),
        rect(10, 8, 20, 10),
        rect(20, 0, 30, 10),
    ];
    let c_sections = vec![
        ax(Axis::X, 5.0, 0, 10),
        ax(Axis::X, 15.0, 0, 2),
        ax(Axis::X, 15.0, 8, 10),
        ax(Axis::X, 25.0, 0, 10),
        ax(Axis::X, 25.0, 1, 5),
        ax(Axis::X, 25.0, 6, 10),
    ];
    assert_eq!(
        run_sweep(&c_rects, c_sections.clone()),
        brute_wires(&c_rects, &c_sections),
        "C-shape + equal-at nested parity mismatch"
    );
    // Nested equal-`at` spans without metal (`A=[0,10], B=[1,5], C=[6,12]` at x=5):
    // B overlaps A and C overlaps A, so all three form one wire independent of
    // Y-reflection or input order.
    let nested_same_at = vec![
        ax(Axis::X, 5.0, 0, 10),
        ax(Axis::X, 5.0, 1, 5),
        ax(Axis::X, 5.0, 6, 12),
    ];
    assert_eq!(run_sweep(&[], nested_same_at.clone()), vec![vec![0, 1, 2]]);
    assert_eq!(
        run_sweep(&[], nested_same_at.clone()),
        brute_wires(&[], &nested_same_at)
    );

    // Fork reflection invariance: `[0,0,3,6] ∪ [3,0,8,2] ∪ [3,4,8,8]` with
    // `A=(1,[0,6])`, `B=(4,[4,8])`, `C=(7,[0,2])` must form one wire in all 8
    // `D_4` orientations (never retiring `A` before `C` arrives).
    let d4_rect = |r: Rect, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if op & 4 != 0 {
                *x = 32 - *x;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (32 - *y, *x);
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
    let d4_sec = |s: &Section, op: usize| -> Section {
        let Span::Axis {
            axis,
            at,
            low,
            high,
        } = s.span
        else {
            panic!("axis section");
        };
        let (mut ax_cur, mut at_cur, mut lo_cur, mut hi_cur) = (axis, at, low, high);
        if op & 4 != 0 {
            match ax_cur {
                Axis::X => at_cur = 32.0 - at_cur,
                Axis::Y => {
                    let (nl, nh) = (32 - hi_cur, 32 - lo_cur);
                    lo_cur = nl;
                    hi_cur = nh;
                }
            }
        }
        for _ in 0..(op & 3) {
            match ax_cur {
                Axis::X => {
                    ax_cur = Axis::Y;
                    let new_at = at_cur;
                    let (nl, nh) = (32 - hi_cur, 32 - lo_cur);
                    at_cur = new_at;
                    lo_cur = nl;
                    hi_cur = nh;
                }
                Axis::Y => {
                    ax_cur = Axis::X;
                    let new_at = 32.0 - at_cur;
                    at_cur = new_at;
                }
            }
        }
        ax(ax_cur, at_cur, lo_cur, hi_cur)
    };
    let fork_rects = [rect(0, 0, 3, 6), rect(3, 0, 8, 2), rect(3, 4, 8, 8)];
    let fork_secs = [
        ax(Axis::X, 1.0, 0, 6),
        ax(Axis::X, 4.0, 4, 8),
        ax(Axis::X, 7.0, 0, 2),
    ];
    for op in 0..8 {
        let tr: Vec<Rect> = fork_rects.iter().map(|&r| d4_rect(r, op)).collect();
        let ts: Vec<Section> = fork_secs.iter().map(|s| d4_sec(s, op)).collect();
        assert_eq!(
            run_sweep(&tr, ts),
            vec![vec![0, 1, 2]],
            "fork wire grouping drifted under D_4 op={op}"
        );
    }

    // Contained narrow bridge surviving a notch on a wider cover:
    // `R=(1,[2,4])`, `S=(2,[0,8])`, `T=(3,[0,8])` with metal missing on
    // `[2,3]×[0,2]` connects `R ~ S` and `R ~ T` into one wire.
    let notch_rects = vec![rect(0, 0, 2, 8), rect(2, 2, 4, 8)];
    let notch_secs = vec![
        ax(Axis::X, 1.0, 2, 4),
        ax(Axis::X, 2.0, 0, 8),
        ax(Axis::X, 3.0, 0, 8),
    ];
    assert_eq!(run_sweep(&notch_rects, notch_secs), vec![vec![0, 1, 2]]);

    // 2. 200 randomized multi-axis cases against the exact symmetric all-pairs
    //    `covered()` oracle, plus X/Y reflection and 90-degree rotation parity.
    let mut seed: u64 = 0x51A0_9988_7766_5544;
    let mut next_u64 = || -> u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for case in 0..200usize {
        let nr = (next_u64() % 18) as usize;
        let mut rects = Vec::with_capacity(nr);
        for _ in 0..nr {
            let x0 = (next_u64() % 16) as i64;
            let x1 = x0 + 1 + (next_u64() % 8) as i64;
            let y0 = (next_u64() % 16) as i64;
            let y1 = y0 + 1 + (next_u64() % 8) as i64;
            rects.push(rect(x0, y0, x1, y1));
        }
        let ns = 2 + (next_u64() % 24) as usize;
        let mut secs = Vec::with_capacity(ns);
        for _ in 0..ns {
            let axis = if (next_u64() & 1) == 0 {
                Axis::X
            } else {
                Axis::Y
            };
            let at = (next_u64() % 32) as f64 * 0.5;
            let lo = (next_u64() % 16) as i64;
            let hi = lo + 1 + (next_u64() % 10) as i64;
            secs.push(ax(axis, at, lo, hi));
        }
        let expected = brute_wires(&rects, &secs);
        assert_eq!(
            run_sweep(&rects, secs.clone()),
            expected,
            "randomized wire grouping mismatch on case {case}"
        );
        for op in [1usize, 4, 6] {
            let tr: Vec<Rect> = rects.iter().map(|&r| d4_rect(r, op)).collect();
            let ts: Vec<Section> = secs.iter().map(|s| d4_sec(s, op)).collect();
            assert_eq!(
                run_sweep(&tr, ts),
                expected,
                "wire grouping drifted under D_4 op={op} on case {case}"
            );
        }
    }

    // 3. Large adversarial stress geometries (all subquadratic):
    // (a) 4,000 disjoint comb teeth;
    let n = 4_000i64;
    let comb_rects: Vec<Rect> = (0..n).map(|k| rect(0, 2 * k, 100, 2 * k + 1)).collect();
    let comb_secs: Vec<Section> = (0..n)
        .flat_map(|k| {
            [
                ax(Axis::X, 10.0, 2 * k, 2 * k + 1),
                ax(Axis::X, 90.0, 2 * k, 2 * k + 1),
            ]
        })
        .collect();
    assert_eq!(run_sweep(&comb_rects, comb_secs).len(), n as usize);

    // (b) 4,000 disconnected islands on the same transverse band;
    let island_rects: Vec<Rect> = (0..n).map(|k| rect(4 * k, 0, 4 * k + 2, 10)).collect();
    let island_secs: Vec<Section> = (0..n)
        .map(|k| ax(Axis::X, (4 * k + 1) as f64, 0, 10))
        .collect();
    assert_eq!(run_sweep(&island_rects, island_secs).len(), n as usize);

    // (c) Staggered stubbed spine: solid spine [0, 1) with increasingly tall
    //     disconnected teeth [0, k + 2) at x = 2k + 0.5;
    let mut spine_rects = vec![rect(0, 0, 2 * n + 10, 1)];
    let mut spine_secs = Vec::with_capacity(n as usize + 1);
    for k in 0..n {
        spine_rects.push(rect(2 * k, 1, 2 * k + 1, k + 2));
        spine_secs.push(ax(Axis::X, 2.0 * (k as f64) + 0.5, 0, k + 2));
    }
    assert_eq!(
        run_sweep(&spine_rects, spine_secs.clone()).len(),
        n as usize
    );
    // Adding a single spine-only section [0, 1) at the far right joins all N teeth.
    spine_secs.push(ax(Axis::X, 2.0 * (n as f64) + 5.0, 0, 1));
    assert_eq!(run_sweep(&spine_rects, spine_secs).len(), 1);

    // (d) Checkerboard: 500 permanent strips crossed by 500 wide alternating rects;
    let cb = 500i64;
    let mut cb_rects = Vec::with_capacity((cb * 2) as usize);
    for k in 0..cb {
        cb_rects.push(rect(0, 2 * k, 4 * cb + 10, 2 * k + 1));
        cb_rects.push(rect(4 * k, 0, 4 * k + 2, 2 * cb));
    }
    let mut cb_secs = Vec::with_capacity((cb * 2) as usize);
    for k in 0..cb {
        cb_secs.push(ax(Axis::X, (4 * k) as f64 + 0.5, 0, 2 * cb));
        cb_secs.push(ax(Axis::X, (4 * k) as f64 + 1.5, 0, 2 * cb));
    }
    assert_eq!(run_sweep(&cb_rects, cb_secs).len(), cb as usize);

    // 4. Operation budget exhaustion refuses cleanly with `Raised::Memory`.
    let tiny_cell = Cell {
        shapes: vec![crate::Shape {
            layer: "m1".into(),
            rect: rect(0, 0, 100, 10),
            net: "a".into(),
        }],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let tiny_net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), vec![0])],
        sections: vec![ax(Axis::X, 10.0, 0, 10), ax(Axis::X, 90.0, 0, 10)],
        ..Default::default()
    };
    let tiny_drawn = Drawn::of(&tiny_net, &tiny_cell, &[]);
    let err = wires_with_budget(&tiny_net, &[0, 1], &tiny_drawn, 8)
        .expect_err("tiny operation budget must refuse");
    assert!(
        matches!(err, Raised::Memory(ref msg) if msg.contains("operation budget")),
        "expected MemoryError on operation budget, got {err:?}"
    );

    // 5. Irrelevant layer rectangles outside `[min_at, max_at]` and large
    //    relevant endpoint sets must be charged before scanning or sorting.
    let mut irrelevant_shapes = vec![crate::Shape {
        layer: "m1".into(),
        rect: rect(0, 0, 4, 1),
        net: "a".into(),
    }];
    for k in 0..10_000i64 {
        irrelevant_shapes.push(crate::Shape {
            layer: "m1".into(),
            rect: rect(10 + 2 * k, 0, 11 + 2 * k, 1),
            net: "a".into(),
        });
    }
    let irr_cell = Cell {
        shapes: irrelevant_shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let irr_net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), (0..irr_cell.shapes.len()).collect())],
        sections: vec![ax(Axis::X, 1.0, 0, 1), ax(Axis::X, 3.0, 0, 1)],
        ..Default::default()
    };
    let irr_drawn = Drawn::of(&irr_net, &irr_cell, &[]);
    let irr_err = wires_with_budget(&irr_net, &[0, 1], &irr_drawn, 500)
        .expect_err("irrelevant layer rects must charge ops before scanning");
    assert!(
        matches!(irr_err, Raised::Memory(ref msg) if msg.contains("operation budget")),
        "expected MemoryError charging irrelevant rects, got {irr_err:?}"
    );
}

#[test]
fn wire_grouping_budget_is_d4_invariant_under_reflection_and_rotation() {
    let ax = |axis: Axis, at: f64, low: i64, high: i64| Section {
        layer: "m1".to_string(),
        span: Span::Axis {
            axis,
            at,
            low,
            high,
        },
        exact_at: None,
    };
    let d4_point = |x: i64, y: i64, op: u8| -> (i64, i64) {
        let (mut x, mut y) = (x, y);
        if (op & 4) != 0 {
            x = -x;
        }
        for _ in 0..(op & 3) {
            (x, y) = (-y, x);
        }
        (x, y)
    };
    let d4_rect = |r: Rect, op: u8| -> Rect {
        let (x0, y0) = d4_point(r.x0, r.y0, op);
        let (x1, y1) = d4_point(r.x1, r.y1, op);
        rect(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
    };
    let d4_section = |s: &Section, op: u8| -> Section {
        let Span::Axis {
            axis,
            at,
            low,
            high,
        } = s.span
        else {
            panic!("axis section expected");
        };
        let (mut ax_cur, mut at_cur, mut lo_cur, mut hi_cur) = (axis, at, low, high);
        if (op & 4) != 0 {
            match ax_cur {
                Axis::X => at_cur = -at_cur,
                Axis::Y => (lo_cur, hi_cur) = (-hi_cur, -lo_cur),
            }
        }
        for _ in 0..(op & 3) {
            // 90-degree CCW rotation: (x, y) -> (-y, x).
            (ax_cur, at_cur, lo_cur, hi_cur) = match ax_cur {
                Axis::X => (Axis::Y, at_cur, -hi_cur, -lo_cur),
                Axis::Y => (Axis::X, -at_cur, lo_cur, hi_cur),
            };
        }
        ax(ax_cur, at_cur, lo_cur, hi_cur)
    };

    // 1. Redundant rectangle extending past one end of the section span:
    //    reflecting x -> -x must spend identical operations and refuse at
    //    the exact same budget.
    let redundant_rects = [rect(-1, 0, 11, 1), rect(-2, 0, 5, 1)];
    let redundant_secs = [ax(Axis::X, 0.0, 0, 1), ax(Axis::X, 10.0, 0, 1)];

    // 2. Asymmetric multi-axis fixture mixing X and Y sections of different
    //    counts plus overlapping and overhanging rectangles.
    let multi_rects = [
        rect(-3, 0, 14, 2),
        rect(-5, 0, 7, 1),
        rect(2, -4, 6, 12),
        rect(2, 3, 5, 15),
    ];
    let multi_secs = [
        ax(Axis::X, 0.0, 0, 2),
        ax(Axis::X, 6.0, 0, 1),
        ax(Axis::X, 12.0, 0, 2),
        ax(Axis::Y, 1.0, 2, 6),
        ax(Axis::Y, 9.0, 2, 5),
    ];

    for (name, base_rects, base_secs) in [
        (
            "redundant_overhang",
            redundant_rects.as_slice(),
            redundant_secs.as_slice(),
        ),
        (
            "asymmetric_multi_axis",
            multi_rects.as_slice(),
            multi_secs.as_slice(),
        ),
    ] {
        let mut expected_cost = None;
        let mut expected_groups: Option<Vec<Vec<usize>>> = None;
        let ks: Vec<usize> = (0..base_secs.len()).collect();
        for op in 0..8u8 {
            let shapes: Vec<crate::Shape> = base_rects
                .iter()
                .map(|&r| crate::Shape {
                    layer: "m1".into(),
                    rect: d4_rect(r, op),
                    net: "a".into(),
                })
                .collect();
            let cell = Cell {
                shapes,
                pins: Vec::new(),
                faces: Vec::new(),
            };
            let net = Network {
                net: "a".to_string(),
                shapes: vec![("m1".to_string(), (0..cell.shapes.len()).collect())],
                sections: base_secs.iter().map(|s| d4_section(s, op)).collect(),
                ..Default::default()
            };
            let drawn = Drawn::of(&net, &cell, &[]);
            let (mut groups, rem) =
                wires_with_budget_and_remaining(&net, &ks, &drawn, MOST_WIRE_GROUP_OPS)
                    .expect("grouping must fit default budget");
            for g in &mut groups {
                g.sort_unstable();
            }
            groups.sort_unstable();
            let used = MOST_WIRE_GROUP_OPS - rem;
            match expected_cost {
                None => {
                    expected_cost = Some(used);
                    expected_groups = Some(groups);
                }
                Some(exp) => {
                    assert_eq!(
                        used, exp,
                        "{name}: op cost drifted at D_4 op={op}: got {used}, expected {exp}"
                    );
                    assert_eq!(
                        groups,
                        *expected_groups.as_ref().unwrap(),
                        "{name}: grouped components drifted at D_4 op={op}"
                    );
                }
            }
            assert!(
                wires_with_budget(&net, &ks, &drawn, used).is_ok(),
                "{name}: exact budget {used} must succeed at D_4 op={op}"
            );
            let err = wires_with_budget(&net, &ks, &drawn, used - 1)
                .expect_err("budget - 1 must refuse in every D_4 orientation");
            assert!(
                matches!(err, Raised::Memory(ref msg) if msg.contains("operation budget")),
                "{name}: unexpected refusal at D_4 op={op}: {err:?}"
            );
        }
    }
}

#[test]
fn wire_grouping_preserves_exact_longitudinal_coord_past_2_53() {
    let shift: i64 = 1i64 << 54;
    let exact_sec = |floor: i128, rem: u128, den: u128, low: i64, high: i64| Section {
        layer: "m1".to_string(),
        span: Span::Axis {
            axis: Axis::X,
            at: (floor as f64) + (rem as f64) / (den as f64),
            low,
            high,
        },
        exact_at: Some(crate::mesh::ExactWorldCoord { floor, rem, den }),
    };

    // 1. Two metal bars [-16, 0] and [1, 16] separated by a 1 nm gap with
    //    sections at x = -1 and x = 1.5: translating by 2^54 nm collapses both
    //    `f64` `at` coordinates to the same float, yet exact coordinates keep
    //    them in two separate wires and preserve exact `crosses` predicates.
    let s_neg1_shifted = exact_sec(i128::from(shift - 1), 0, 1, 0, 4);
    let s_pos1p5_shifted = exact_sec(i128::from(shift + 1), 1, 2, 0, 4);
    let Span::Axis { at: at_a, .. } = s_neg1_shifted.span else {
        unreachable!()
    };
    let Span::Axis { at: at_b, .. } = s_pos1p5_shifted.span else {
        unreachable!()
    };
    assert_eq!(at_a, at_b, "f64 coordinates must collide at 2^54 nm");

    for offset in [0i64, shift] {
        let left_bar = rect(offset - 16, 0, offset, 4);
        let right_bar = rect(offset + 1, 0, offset + 16, 4);
        let cell = Cell {
            shapes: vec![
                crate::Shape {
                    layer: "m1".into(),
                    rect: left_bar,
                    net: "a".into(),
                },
                crate::Shape {
                    layer: "m1".into(),
                    rect: right_bar,
                    net: "a".into(),
                },
            ],
            pins: Vec::new(),
            faces: Vec::new(),
        };
        let sec0 = exact_sec(i128::from(offset - 1), 0, 1, 0, 4);
        let sec1 = exact_sec(i128::from(offset + 1), 1, 2, 0, 4);
        assert!(crosses(&sec0, &left_bar) && !crosses(&sec0, &right_bar));
        assert!(!crosses(&sec1, &left_bar) && crosses(&sec1, &right_bar));
        let net = Network {
            net: "a".to_string(),
            shapes: vec![("m1".to_string(), vec![0, 1])],
            sections: vec![sec0, sec1],
            ..Default::default()
        };
        let drawn = Drawn::of(&net, &cell, &[]);
        let groups = wires(&net, &[0, 1], &drawn).expect("wires");
        assert_eq!(
            groups,
            vec![vec![0], vec![1]],
            "offset={offset}: separated bars must stay in two distinct wires"
        );
    }

    // 2. Redundant rectangle ending at x = -7 with sections at x = -7, 2, 11:
    //    translating by 2^54 nm rounds `2^54 - 7` down to `2^54 - 8` in f64,
    //    yet exact coordinates exclude the redundant rectangle and spend the
    //    exact same operation budget at offset 0 and offset 2^54.
    let mut costs = Vec::new();
    for offset in [0i64, shift] {
        let cell = Cell {
            shapes: vec![
                crate::Shape {
                    layer: "m1".into(),
                    rect: rect(offset - 20, 0, offset - 7, 4),
                    net: "a".into(),
                },
                crate::Shape {
                    layer: "m1".into(),
                    rect: rect(offset - 7, 0, offset + 20, 4),
                    net: "a".into(),
                },
            ],
            pins: Vec::new(),
            faces: Vec::new(),
        };
        let net = Network {
            net: "a".to_string(),
            shapes: vec![("m1".to_string(), vec![0, 1])],
            sections: vec![
                exact_sec(i128::from(offset - 7), 0, 1, 0, 4),
                exact_sec(i128::from(offset + 2), 0, 1, 0, 4),
                exact_sec(i128::from(offset + 11), 0, 1, 0, 4),
            ],
            ..Default::default()
        };
        let drawn = Drawn::of(&net, &cell, &[]);
        let (groups, rem) =
            wires_with_budget_and_remaining(&net, &[0, 1, 2], &drawn, MOST_WIRE_GROUP_OPS)
                .expect("wires");
        assert_eq!(groups, vec![vec![0, 1, 2]]);
        costs.push(MOST_WIRE_GROUP_OPS - rem);
    }
    assert_eq!(
        costs[0], costs[1],
        "wire-grouping op budget must stay invariant across 2^54 nm translation"
    );

    // 3. End-to-end meshed network across a 1 nm gap translated by 2^54 nm
    //    propagates `Run.exact_at -> Section.exact_at -> wires()` without
    //    merging across the gap.
    let mut rules = Rules {
        wires: vec!["m1".to_string()],
        ..Default::default()
    };
    rules.min_width_nm.insert("m1".to_string(), 4);
    let mut group_counts = Vec::new();
    for offset in [0i64, shift] {
        let cell = Cell {
            shapes: vec![
                crate::Shape {
                    layer: "m1".into(),
                    rect: rect(offset - 16, 0, offset, 4),
                    net: "a".into(),
                },
                crate::Shape {
                    layer: "m1".into(),
                    rect: rect(offset + 1, 0, offset + 16, 4),
                    net: "a".into(),
                },
            ],
            pins: Vec::new(),
            faces: Vec::new(),
        };
        let nets = crate::networks(&cell, &rules, crate::MeshSize::UNIT, 3.0, None)
            .expect("build shifted bars");
        let net = &nets[0];
        let x_ks: Vec<usize> = (0..net.sections.len())
            .filter(|&k| matches!(net.sections[k].span, Span::Axis { axis: Axis::X, .. }))
            .collect();
        assert!(x_ks.len() >= 2);
        let drawn = Drawn::of(net, &cell, &[]);
        let groups = wires(net, &x_ks, &drawn).expect("wires");
        group_counts.push(groups.len());
    }
    assert_eq!(group_counts, vec![2, 2]);

    // 4. Zero operation budget refuses immediately before setup allocations.
    let zero_net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), Vec::new())],
        sections: vec![exact_sec(0, 0, 1, 0, 4), exact_sec(10, 0, 1, 0, 4)],
        ..Default::default()
    };
    let zero_cell = Cell::default();
    let zero_drawn = Drawn::of(&zero_net, &zero_cell, &[]);
    assert!(matches!(
        wires_with_budget(&zero_net, &[0, 1], &zero_drawn, 0),
        Err(Raised::Memory(ref msg)) if msg.contains("operation budget")
    ));

    // 5. Mutating a meshed section's span via `set_span` clears any cached
    //    exact coordinate so `middle()`, `crosses()`, and `wires()` stay
    //    synchronized.
    let mut edited = exact_sec(4, 0, 1, 0, 4);
    assert_eq!(edited.middle().0, 4.0);
    edited.set_span(Span::Axis {
        axis: Axis::X,
        at: 12.0,
        low: 0,
        high: 4,
    });
    assert_eq!(edited.middle().0, 12.0);
    let bar_left = rect(0, 0, 8, 4);
    let bar_right = rect(10, 0, 16, 4);
    assert!(!crosses(&edited, &bar_left));
    assert!(crosses(&edited, &bar_right));
    let edit_cell = Cell {
        shapes: vec![
            crate::Shape {
                layer: "m1".into(),
                rect: bar_left,
                net: "a".into(),
            },
            crate::Shape {
                layer: "m1".into(),
                rect: bar_right,
                net: "a".into(),
            },
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let edit_net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), vec![0, 1])],
        sections: vec![edited, exact_sec(4, 0, 1, 0, 4), exact_sec(14, 0, 1, 0, 4)],
        ..Default::default()
    };
    let edit_drawn = Drawn::of(&edit_net, &edit_cell, &[]);
    let edit_groups = wires(&edit_net, &[0, 1, 2], &edit_drawn).expect("wires");
    assert_eq!(edit_groups, vec![vec![0, 2], vec![1]]);
}

#[test]
fn hand_constructed_sections_preserve_sub_ulp_reflection_symmetry_and_run_new() {
    let p54 = 2.0_f64.powi(-54);
    let p55 = 2.0_f64.powi(-55);
    assert!(LongCoord::from_f64(-p54) < LongCoord::from_f64(-p55));
    assert!(LongCoord::from_f64(-p55) < LongCoord::from_f64(0.0));
    assert!(LongCoord::from_f64(0.0) < LongCoord::from_f64(p55));
    assert!(LongCoord::from_f64(p55) < LongCoord::from_f64(p54));

    // Exact cross-variant ordering (`Exact`, `FloatBits`, `OneMinusFloatBits`),
    // including the Sterbenz boundary `1 - 2^-53` vs `2^-54`.
    let one_m53 = 1.0_f64 - 2.0_f64.powi(-53);
    assert!(
        LongFrac::FloatBits(one_m53.to_bits()) < LongFrac::OneMinusFloatBits(p54.to_bits()),
        "1 - 2^-53 must compare strictly less than 1 - 2^-54"
    );
    assert_eq!(
        LongFrac::FloatBits(one_m53.to_bits()),
        LongFrac::OneMinusFloatBits(2.0_f64.powi(-53).to_bits())
    );
    assert_eq!(
        LongCoord::from_f64(-3.25),
        LongCoord {
            floor: -4,
            frac: LongFrac::Exact { rem: 3, den: 4 },
        }
    );
    assert!(LongCoord::from_f64(-f64::MIN_POSITIVE) < LongCoord::from_f64(0.0));
    assert!(LongCoord::from_f64(-f64::from_bits(1)) < LongCoord::from_f64(0.0));

    // Two `Section::new` spans at `-2^-54` and `-2^-55` stay distinct and
    // unjoined with empty drawn metal, matching their reflections `+2^-54` and
    // `+2^-55` (and matching spans supplied via `set_span`).
    let empty_cell = Cell::default();
    for (a, b) in [(-p54, -p55), (p54, p55)] {
        let s0 = Section::new(
            "m1",
            Span::Axis {
                axis: Axis::X,
                at: a,
                low: 0,
                high: 1,
            },
        );
        let mut s1 = Section::new(
            "m1",
            Span::Axis {
                axis: Axis::X,
                at: 99.0,
                low: 0,
                high: 1,
            },
        );
        s1.set_span(Span::Axis {
            axis: Axis::X,
            at: b,
            low: 0,
            high: 1,
        });
        let net = Network {
            net: "a".to_string(),
            shapes: vec![("m1".to_string(), Vec::new())],
            sections: vec![s0, s1],
            ..Default::default()
        };
        let drawn = Drawn::of(&net, &empty_cell, &[]);
        let groups = wires(&net, &[0, 1], &drawn).expect("wires");
        assert_eq!(
            groups.len(),
            2,
            "sections at {a:e} and {b:e} must remain distinct"
        );
    }

    // Public `Run::new` constructs a run cleanly and `set_span` updates it.
    let initial_span = Span::Axis {
        axis: Axis::X,
        at: 1.5,
        low: 0,
        high: 4,
    };
    let mut run = crate::mesh::Run::new(initial_span, vec![(0, 1)]);
    assert_eq!(run.span(), initial_span);
    assert_eq!(run.faces, vec![(0, 1)]);
    let next_span = Span::Axis {
        axis: Axis::Y,
        at: -p54,
        low: 0,
        high: 4,
    };
    run.set_span(next_span);
    assert_eq!(run.span(), next_span);
}

/// BVH-indexed `Drawn::crossed` and `Drawn::holder` match linear-scan
/// semantics (exact shapes in original layer order, exact single-vs-multiple
/// owner attribution) across axis sections (including exact `> 2^53 nm`
/// coordinates), positive- and negative-slope diagonal sections, coincident
/// duplicates, and large layers with thousands of shapes.
#[test]
fn drawn_bvh_matches_linear_crossed_and_holder_across_axis_diagonal_and_large_layers() {
    let linear_crossed = |rects: &[Rect], sec: &Section| -> Vec<Rect> {
        rects.iter().copied().filter(|r| crosses(sec, r)).collect()
    };
    let linear_holder =
        |rects: &[Rect], ks: &[usize], owners: &[Holder], sec: &Section| -> Holder {
            let none = Holder::default();
            let found: HashSet<&Holder> = rects
                .iter()
                .zip(ks)
                .filter(|(r, _)| crosses(sec, r))
                .map(|(_, &k)| owners.get(k).unwrap_or(&none))
                .collect();
            only(found)
        };

    // 1. Mixed overlapping, abutting, coincident, and far shapes with
    //    multiple owners across Axis::X, Axis::Y, and +/- slope Diagonals.
    let raw_rects = vec![
        Rect {
            x0: 0,
            y0: 0,
            x1: 100,
            y1: 100,
        },
        Rect {
            x0: 100,
            y0: 0,
            x1: 200,
            y1: 100,
        },
        Rect {
            x0: 50,
            y0: 50,
            x1: 150,
            y1: 150,
        },
        Rect {
            x0: 50,
            y0: 50,
            x1: 150,
            y1: 150,
        }, // coincident duplicate
        Rect {
            x0: 200,
            y0: 100,
            x1: 300,
            y1: 200,
        },
        Rect {
            x0: -50,
            y0: 120,
            x1: 20,
            y1: 180,
        },
    ];
    let owners: Vec<Holder> = vec![
        ("X0".into(), "n0".into()),
        ("X1".into(), "n1".into()),
        ("X2".into(), "n2".into()),
        ("X2".into(), "n2".into()), // same owner on coincident duplicate
        ("X3".into(), "n3".into()),
        ("X0".into(), "n0".into()),
    ];
    // Pad with distant disjoint shapes so the layer crosses the BVH shape
    // threshold (`>= 32`), allowing both fresh linear and BVH-prepared checks.
    let mut raw_rects = raw_rects;
    let mut owners = owners;
    for i in 0..32i64 {
        raw_rects.push(Rect {
            x0: 10_000 + i * 20,
            y0: 10_000,
            x1: 10_010 + i * 20,
            y1: 10_010,
        });
        owners.push((format!("PAD{i}"), "pad".into()));
    }
    let cell = Cell {
        shapes: raw_rects
            .iter()
            .map(|&rect| crate::Shape {
                layer: "m1".into(),
                rect,
                net: "a".into(),
            })
            .collect(),
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let ks: Vec<usize> = (0..raw_rects.len()).collect();
    let net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), ks.clone())],
        ..Default::default()
    };
    let make_sec = |span: Span| Section::new("m1", span);
    let sections = [
        // Axis::X on shared edge x = 100 (hits 0, 1, 2, 3 -> multiple owners)
        make_sec(Span::Axis {
            axis: Axis::X,
            at: 100.0,
            low: 0,
            high: 150,
        }),
        // Axis::X hitting only coincident pair (2, 3 -> single owner X2)
        make_sec(Span::Axis {
            axis: Axis::X,
            at: 120.0,
            low: 110,
            high: 140,
        }),
        // Axis::X hitting nothing
        make_sec(Span::Axis {
            axis: Axis::X,
            at: 500.0,
            low: 0,
            high: 200,
        }),
        // Axis::Y hitting 0 & 1
        make_sec(Span::Axis {
            axis: Axis::Y,
            at: 25.0,
            low: 10,
            high: 150,
        }),
        // Axis::Y hitting only 5 (owner X0)
        make_sec(Span::Axis {
            axis: Axis::Y,
            at: 150.0,
            low: -60,
            high: 0,
        }),
        // Positive-slope Diagonal crossing 0, 2, 3, 4
        make_sec(Span::Diagonal {
            x0: 10,
            y0: 10,
            x1: 250,
            y1: 190,
        }),
        // Positive-slope Diagonal touching only corner/exterior
        make_sec(Span::Diagonal {
            x0: 100,
            y0: 150,
            x1: 200,
            y1: 250,
        }),
        // Negative-slope Diagonal crossing 2, 3, 1
        make_sec(Span::Diagonal {
            x0: 60,
            y0: 140,
            x1: 180,
            y1: 20,
        }),
        // Negative-slope Diagonal hitting only 4
        make_sec(Span::Diagonal {
            x0: 210,
            y0: 190,
            x1: 290,
            y1: 110,
        }),
    ];
    // Test every section on a fresh unindexed `Drawn` (linear path) AND on a
    // BVH-prepared `Drawn` (indexed path) so every axis and diagonal branch
    // exercises both implementations.
    let prepared = Drawn::of(&net, &cell, &owners);
    prepared.prepare_layer("m1", usize::MAX);
    assert!(prepared.has_bvh("m1"));
    for sec in &sections {
        let linear = Drawn::of(&net, &cell, &owners);
        let expected_crossed = linear_crossed(&raw_rects, sec);
        let expected_holder = linear_holder(&raw_rects, &ks, &owners, sec);
        assert_eq!(
            linear.crossed(sec),
            expected_crossed,
            "linear crossed mismatch for {:?}",
            sec.span
        );
        assert_eq!(
            linear.holder(sec),
            expected_holder,
            "linear holder mismatch for {:?}",
            sec.span
        );
        assert!(
            !linear.has_bvh("m1"),
            "single-section linear queries must not build a BVH"
        );
        assert_eq!(
            prepared.crossed(sec),
            expected_crossed,
            "BVH crossed mismatch for {:?}",
            sec.span
        );
        assert_eq!(
            prepared.holder(sec),
            expected_holder,
            "BVH holder mismatch for {:?}",
            sec.span
        );
    }

    // 2. Exact > 2^53 nm longitudinal coordinate preservation (verified on both
    //    linear and indexed BVH paths).
    let base: i64 = (1i64 << 54) + 1;
    let mut hi_rects: Vec<Rect> = vec![
        Rect {
            x0: base,
            y0: 0,
            x1: base + 2,
            y1: 10,
        },
        Rect {
            x0: base + 2,
            y0: 0,
            x1: base + 4,
            y1: 10,
        },
    ];
    let mut hi_owners: Vec<Holder> = vec![("H0".into(), "a".into()), ("H1".into(), "b".into())];
    for i in 0..32i64 {
        hi_rects.push(Rect {
            x0: base + 1_000 + i * 20,
            y0: 0,
            x1: base + 1_010 + i * 20,
            y1: 10,
        });
        hi_owners.push((format!("HP{i}"), "p".into()));
    }
    let hi_cell = Cell {
        shapes: hi_rects
            .iter()
            .map(|&rect| crate::Shape {
                layer: "m1".into(),
                rect,
                net: "a".into(),
            })
            .collect(),
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let hi_net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), (0..hi_rects.len()).collect())],
        ..Default::default()
    };
    let mut sec_exact = Section::new(
        "m1",
        Span::Axis {
            axis: Axis::X,
            at: base as f64,
            low: 0,
            high: 10,
        },
    );
    sec_exact.exact_at = Some(crate::mesh::ExactWorldCoord {
        floor: i128::from(base) + 1,
        rem: 0,
        den: 1,
    });
    let hi_linear = Drawn::of(&hi_net, &hi_cell, &hi_owners);
    assert_eq!(hi_linear.crossed(&sec_exact), vec![hi_rects[0]]);
    assert_eq!(hi_linear.holder(&sec_exact), hi_owners[0]);
    assert!(!hi_linear.has_bvh("m1"));
    let hi_prepared = Drawn::of(&hi_net, &hi_cell, &hi_owners);
    hi_prepared.prepare_layer("m1", usize::MAX);
    assert!(hi_prepared.has_bvh("m1"));
    assert_eq!(hi_prepared.crossed(&sec_exact), vec![hi_rects[0]]);
    assert_eq!(hi_prepared.holder(&sec_exact), hi_owners[0]);

    // 3. Large layer scaling (4,096 shapes, threshold = 4 * 12 = 48 queries):
    //    - Worst + 2 failing runs (6 planned queries) stays BVH-free.
    //    - Planned multi-section workload builds upfront before query 1.
    //    - Unprepared caller transitions cleanly once query count reaches 48.
    let n = 4_096usize;
    let large_rects: Vec<Rect> = (0..n)
        .map(|i| {
            let x = (i as i64) * 100;
            Rect {
                x0: x,
                y0: 0,
                x1: x + 40,
                y1: 40,
            }
        })
        .collect();
    let large_owners: Vec<Holder> = (0..n).map(|i| (format!("U{i}"), "n".to_string())).collect();
    let large_cell = Cell {
        shapes: large_rects
            .iter()
            .map(|&rect| crate::Shape {
                layer: "m1".into(),
                rect,
                net: "a".into(),
            })
            .collect(),
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let large_net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), (0..n).collect())],
        ..Default::default()
    };
    let few_rows = Drawn::of(&large_net, &large_cell, &large_owners);
    few_rows.prepare_layer("m1", 6);
    assert!(!few_rows.has_bvh("m1"));
    for (i, &expected_rect) in large_rects.iter().take(3).enumerate() {
        let sec = make_sec(Span::Axis {
            axis: Axis::X,
            at: (expected_rect.x0 + 20) as f64,
            low: 0,
            high: 40,
        });
        assert_eq!(few_rows.crossed(&sec), vec![expected_rect]);
        assert_eq!(few_rows.holder(&sec), large_owners[i]);
    }
    assert!(
        !few_rows.has_bvh("m1"),
        "worst + 2 failing runs on 4,096 shapes must not build a BVH"
    );

    let many_rows = Drawn::of(&large_net, &large_cell, &large_owners);
    many_rows.prepare_layer("m1", n * 2);
    assert!(
        many_rows.has_bvh("m1"),
        "planned multi-section workload must build BVH upfront"
    );

    // Below-minimum layer (31 shapes) never builds a BVH even with maximal
    // planned query count.
    let small_n = 31usize;
    let small_rects: Vec<Rect> = (0..small_n)
        .map(|i| {
            let x = (i as i64) * 100;
            Rect {
                x0: x,
                y0: 0,
                x1: x + 40,
                y1: 40,
            }
        })
        .collect();
    let small_owners: Vec<Holder> = (0..small_n)
        .map(|i| (format!("S{i}"), "n".to_string()))
        .collect();
    let small_cell = Cell {
        shapes: small_rects
            .iter()
            .map(|&rect| crate::Shape {
                layer: "m1".into(),
                rect,
                net: "a".into(),
            })
            .collect(),
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let small_net = Network {
        net: "a".to_string(),
        shapes: vec![("m1".to_string(), (0..small_n).collect())],
        ..Default::default()
    };
    let small_drawn = Drawn::of(&small_net, &small_cell, &small_owners);
    small_drawn.prepare_layer("m1", usize::MAX);
    assert!(
        !small_drawn.has_bvh("m1"),
        "layers below the 32-shape minimum must not build a BVH even at usize::MAX"
    );
    let small_sec = make_sec(Span::Axis {
        axis: Axis::X,
        at: 20.0,
        low: 0,
        high: 40,
    });
    assert_eq!(small_drawn.crossed(&small_sec), vec![small_rects[0]]);
    assert_eq!(small_drawn.holder(&small_sec), small_owners[0]);
    assert!(!small_drawn.has_bvh("m1"));

    let large_drawn = Drawn::of(&large_net, &large_cell, &large_owners);
    let threshold = min_queries_for_tree(n).expect("4,096 shapes has a BVH threshold");
    assert_eq!(threshold, 48);
    for (i, &expected_rect) in large_rects.iter().enumerate() {
        let sec = make_sec(Span::Axis {
            axis: Axis::X,
            at: (expected_rect.x0 + 20) as f64,
            low: 0,
            high: 40,
        });
        assert_eq!(large_drawn.crossed(&sec), vec![expected_rect]);
        assert_eq!(large_drawn.holder(&sec), large_owners[i]);
        let done_queries = (i + 1) * 2;
        if done_queries < threshold {
            assert!(
                !large_drawn.has_bvh("m1"),
                "below-threshold queries must stay linear (after {done_queries} queries)"
            );
        } else if done_queries == threshold {
            assert!(
                large_drawn.has_bvh("m1"),
                "reaching threshold ({threshold}) must build the BVH"
            );
        }
    }
}

#[test]
fn region_groups_from_groups_filters_singletons_duplicates_and_overlaps() {
    let empty = RegionGroups::from_groups([vec![], vec![7], vec![7, 7]]);
    assert!(empty.is_empty());
    assert_eq!(empty.group_of(7), None);

    let groups = RegionGroups::from_groups([
        vec![10, 20, 10, 30],
        vec![20, 40], // 20 already assigned -> leaves singleton 40, discarded
        vec![50, 60],
    ]);
    assert!(!groups.is_empty());
    assert_eq!(groups.group_of(10), groups.group_of(20));
    assert_eq!(groups.group_of(10), groups.group_of(30));
    assert_eq!(groups.group_of(40), None);
    assert_eq!(groups.group_of(50), groups.group_of(60));
    assert_ne!(groups.group_of(10), groups.group_of(50));
}

/// Proportional switching RHS grouping matches ungrouped measuring across:
/// - two multi-region groups (including regions sharing a feed node and
///   separate feed nodes) plus an ungrouped region on one component,
/// - a second disconnected component on the same net,
/// - forced chunking (`solve_chunk = Some(1)`) and tiling (`response_tile = Some(4)`),
/// - an all-grounded (`size == 0`) component, and
/// - a spying [`Derive`] implementation verifying only one representative region
///   per group is ever read while matching `State::Held` bit-for-bit.
#[test]
fn switching_rhs_grouping_matches_ungrouped_and_reads_representatives_only() {
    use std::cell::RefCell;

    struct SpyDerived {
        times: Vec<f64>,
        entered: Vec<i64>,
        by_region: HashMap<i64, Vec<f64>>,
        calls: RefCell<Vec<Vec<i64>>>,
    }

    impl Derive for SpyDerived {
        fn state(&self) -> &str {
            "sw"
        }
        fn condition(&self) -> &str {
            "tt"
        }
        fn points(&self) -> usize {
            self.times.len()
        }
        fn times(&self) -> Result<Vec<f64>, Raised> {
            Ok(self.times.clone())
        }
        fn entered(&self) -> &[i64] {
            &self.entered
        }
        fn regions(&self, regions: &[i64]) -> Result<Derived, Raised> {
            self.calls.borrow_mut().push(regions.to_vec());
            let amperes: Vec<Option<Vec<f64>>> = regions
                .iter()
                .map(|r| self.by_region.get(r).cloned())
                .collect();
            let gross: Vec<Option<Vec<f64>>> = amperes
                .iter()
                .map(|row| row.as_ref().map(|v| v.iter().map(|x| x.abs()).collect()))
                .collect();
            let left_out = vec![None; regions.len()];
            Ok(Derived {
                amperes,
                gross,
                left_out,
            })
        }
        fn key(&self) -> usize {
            1
        }
        fn representative_reads_preserve_errors(&self) -> bool {
            true
        }
    }

    let tech = Tech::new(gf180()).expect("gf180mcuD");
    // Component 1: m1 bus x=0..16000, y=0..600 with pin at right end.
    //   - Group A: 4 regions (c1[0..4]), with c1[0] and c1[1] sharing the
    //     leftmost contact neighborhood and c1[2], c1[3] spaced along the bus.
    //   - Group B: 2 regions (c1[4], c1[5]) along the bus.
    //   - Ungrouped: region c1[6] near the middle.
    // Component 2 (disconnected, same net `a`): m1 bus x=0..6000, y=4000..4600
    //   with pin at right end and Group A regions (c2[0], c2[1]) + Group B (c2[2]).
    let mut sketch = Sketch::default();
    let c1: Vec<i64> = [
        (0, 400),
        (500, 900),
        (2000, 2400),
        (4000, 4400),
        (6000, 6400),
        (8000, 8400),
        (10000, 10400),
    ]
    .iter()
    .map(|&(x0, x1)| sketch.diffusion("a", rect(x0, 100, x1, 500)))
    .collect();
    let c2: Vec<i64> = [(0, 400), (1600, 2000), (3200, 3600)]
        .iter()
        .map(|&(x0, x1)| sketch.diffusion("a", rect(x0, 4100, x1, 4500)))
        .collect();
    sketch.add("m1", rect(0, 0, 16000, 600), "a");
    sketch.add("m1", rect(0, 4000, 6000, 4600), "a");
    sketch.pin("a", "m1", rect(15400, 0, 16000, 600));
    sketch.pin("a", "m1", rect(5400, 4000, 6000, 4600));
    let cell = sketch.cell();
    let rules = rules_of(&tech, &cell);

    let times = vec![0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let wave_a = vec![0.4 * MA, -0.3 * MA, 0.5 * MA, -0.2 * MA, 0.4 * MA];
    let wave_b = vec![-0.25 * MA, 0.35 * MA, -0.15 * MA, 0.45 * MA, -0.25 * MA];
    let wave_u = vec![0.1 * MA, 0.2 * MA, -0.6 * MA, 0.3 * MA, 0.1 * MA];

    let entries: Vec<(i64, Vec<f64>)> = vec![
        (c1[0], wave_a.clone()),
        (c1[1], wave_a.clone()),
        (c1[2], wave_a.clone()),
        (c1[3], wave_a.clone()),
        (c1[4], wave_b.clone()),
        (c1[5], wave_b.clone()),
        (c1[6], wave_u.clone()),
        (c2[0], wave_a.clone()),
        (c2[1], wave_a.clone()),
        (c2[2], wave_b.clone()),
    ];
    let mut sw = entering(Some(times.clone()), &entries);
    sw.state = "sw".to_string();
    sw.condition = "tt".to_string();

    let groups = RegionGroups::from_groups([
        vec![c1[0], c1[1], c1[2], c1[3], c2[0], c2[1]],
        vec![c1[4], c1[5], c2[2]],
    ]);

    let held_ref = [State::Held(&sw)];
    let (base_nets, base_probs) = measure_states_with_options_and_groups(
        &cell,
        &[],
        None,
        &rules,
        &tech,
        125.0,
        &held_ref,
        MeshSize::UNIT,
        3.0,
        NetworkBudgets::streaming(),
        SolveOptions::default(),
        None,
    )
    .expect("ungrouped baseline");
    let (grp_nets, grp_probs) = measure_states_with_options_and_groups(
        &cell,
        &[],
        None,
        &rules,
        &tech,
        125.0,
        &held_ref,
        MeshSize::UNIT,
        3.0,
        NetworkBudgets::streaming(),
        SolveOptions {
            solve_chunk: Some(1),
            response_tile: Some(4),
        },
        Some(&groups),
    )
    .expect("grouped chunked/tiled");

    assert!(base_probs.is_empty(), "{base_probs:?}");
    assert_eq!(grp_probs, base_probs);
    assert_eq!(grp_nets.len(), 1);
    assert_eq!(grp_nets.len(), base_nets.len());
    for (gn, bn) in grp_nets.iter().zip(&base_nets) {
        assert_eq!(gn.net, bn.net);
        let rel_amp = (gn.amperes - bn.amperes).abs() / bn.amperes.abs().max(1e-30);
        assert!(
            rel_amp < 1e-12,
            "amperes mismatch: {} vs {}",
            gn.amperes,
            bn.amperes
        );
        assert_eq!(gn.layers.len(), bn.layers.len());
        for (gl, bl) in gn.layers.iter().zip(&bn.layers) {
            assert_eq!(gl.layer, bl.layer);
            assert_eq!(gl.over.len(), bl.over.len());
            let gw = gl.worst.as_option().expect("worst");
            let bw = bl.worst.as_option().expect("worst");
            assert_eq!(gw.figure, bw.figure);
            assert_eq!(gw.state, bw.state);
            assert_eq!(gw.resistances, bw.resistances);
            assert_eq!(gw.exit, bw.exit);
            let rel_v = (gw.value_ma - bw.value_ma).abs() / bw.value_ma.abs().max(1e-30);
            assert!(
                rel_v < 1e-12,
                "{}:{} value mismatch: {} vs {}",
                gn.net,
                gl.layer,
                gw.value_ma,
                bw.value_ma
            );
        }
    }

    // Derived spy: must only request representative regions (3 on net-wide
    // collect, 3 on comp 1, 2 on comp 2), and must match State::Held grouped
    // bit-for-bit!
    let spy = SpyDerived {
        times,
        entered: entries.iter().map(|(r, _)| *r).collect(),
        by_region: entries.into_iter().collect(),
        calls: RefCell::new(Vec::new()),
    };
    let derived_ref = [State::Derived(&spy)];
    let (der_nets, der_probs) = measure_states_with_groups(
        &cell,
        &[],
        &rules,
        &tech,
        125.0,
        &derived_ref,
        MeshSize::UNIT,
        3.0,
        Some(&groups),
    )
    .expect("derived grouped");
    let (held_grp_default, held_grp_probs) = measure_states_with_groups(
        &cell,
        &[],
        &rules,
        &tech,
        125.0,
        &held_ref,
        MeshSize::UNIT,
        3.0,
        Some(&groups),
    )
    .expect("held grouped default");
    assert_eq!(
        der_nets, held_grp_default,
        "State::Derived and State::Held must match bit-for-bit"
    );
    assert_eq!(der_probs, held_grp_probs);
    let calls = spy.calls.borrow();
    assert!(!calls.is_empty());
    // Net-wide collect sees reps [c1[0], c1[4], c1[6]] (3 instead of 10).
    let expected_net_reps = vec![c1[0], c1[4], c1[6]];
    let expected_c2_reps = vec![c2[0], c2[2]];
    assert_eq!(calls[0], expected_net_reps);
    for call in calls.iter().skip(1) {
        assert!(
            *call == expected_net_reps || *call == expected_c2_reps,
            "expected only component representative regions, got {call:?}"
        );
    }

    // All-grounded (`size == 0`) exit with grouped regions.
    let mut g_sketch = Sketch::default();
    let gr0 = g_sketch.diffusion("a", rect(0, 0, 360, 360));
    let gr1 = g_sketch.diffusion("a", rect(0, 0, 360, 360));
    g_sketch.add("m1", rect(0, 0, 360, 360), "a");
    g_sketch.add("via1", rect(65, 65, 295, 295), "a");
    g_sketch.add("m2", rect(0, 0, 360, 360), "a");
    g_sketch.pin("a", "m1", rect(0, 0, 360, 360));
    g_sketch.pin("a", "m2", rect(0, 0, 360, 360));
    let grounded = g_sketch.cell();
    let g_rules = rules_of(&tech, &grounded);
    let mut g_sw = entering(
        Some(vec![0.0, 1e-9, 2e-9]),
        &[(gr0, vec![MA, -MA, MA]), (gr1, vec![MA, -MA, MA])],
    );
    g_sw.state = "sw".to_string();
    let g_groups = RegionGroups::from_groups([vec![gr0, gr1]]);
    let g_ref = [State::Held(&g_sw)];
    let g_base = measure_states(
        &grounded,
        &[],
        &g_rules,
        &tech,
        125.0,
        &g_ref,
        MeshSize::UNIT,
        3.0,
    )
    .expect("grounded ungrouped");
    let g_got = measure_states_with_groups(
        &grounded,
        &[],
        &g_rules,
        &tech,
        125.0,
        &g_ref,
        MeshSize::UNIT,
        3.0,
        Some(&g_groups),
    )
    .expect("grounded grouped");
    assert_eq!(g_got, g_base);
}

/// Non-finite or overflowing combined shares fall back cleanly without
/// reordering interleaved regions, and `State::Held` broadcast validation still
/// checks non-representative members with `amperes`-before-`gross` precedence.
#[test]
fn switching_rhs_grouping_nonfinite_share_fallback_and_held_validation() {
    // 1. Any non-finite share on a component causes `build_switching_basis` to
    //    return `None`, preserving exact ungrouped column order and first
    //    offending RHS index/row/value (even with interleaved [10, 20, 30, 40, 50]).
    let feeds_nan = Feeds::from_dense(
        vec![0, 1],
        vec![10, 20, 30, 40, 50],
        vec![
            vec![0.5, f64::INFINITY, f64::NAN, 0.5, 0.5],
            vec![0.5, 0.0, 0.0, 0.5, 0.5],
        ],
    );
    let comp_interleaved = ComponentFeeds {
        member: vec![true, true],
        ons: vec![0, 1],
        dc_here: Vec::new(),
        here: vec![0, 1, 2, 3, 4],
        share: HashMap::new(),
        active: Vec::new(),
    };
    let interleaved_groups = RegionGroups::from_groups([vec![10, 30], vec![40, 50]]);
    assert!(
        build_switching_basis(&feeds_nan, &comp_interleaved, Some(&interleaved_groups)).is_none(),
        "any non-finite share on the component must keep exact ungrouped RHS order"
    );

    // Interleaved finite sum overflow on `[10, 30]` while `[40, 50]` merges
    // must keep `[10, 20, 30]` in exact original order (`30` after `20`).
    let feeds_interleaved_ovf = Feeds::from_dense(
        vec![0, 1],
        vec![10, 20, 30, 40, 50],
        vec![
            vec![f64::MAX, 0.25, f64::MAX, 0.5, 0.5],
            vec![0.0, 0.75, 0.0, 0.5, 0.5],
        ],
    );
    let basis_ovf = build_switching_basis(
        &feeds_interleaved_ovf,
        &comp_interleaved,
        Some(&interleaved_groups),
    )
    .expect("finite group [40, 50] still collapses while [10, 30] falls back in place");
    assert_eq!(basis_ovf.rep_regions, vec![10, 20, 30, 40]);
    assert_eq!(basis_ovf.rep_indices, vec![0, 1, 2, 3]);
    assert_eq!(basis_ovf.basis_shares[3], vec![(0, 1.0), (1, 1.0)]);

    // Sum overflow on the only group returns None (full fallback to ungrouped).
    let feeds_ovf = Feeds::from_dense(vec![0], vec![10, 20], vec![vec![f64::MAX, f64::MAX]]);
    let comp_ovf = ComponentFeeds {
        member: vec![true],
        ons: vec![0],
        dc_here: Vec::new(),
        here: vec![0, 1],
        share: HashMap::new(),
        active: Vec::new(),
    };
    let pair_groups = RegionGroups::from_groups([vec![10, 20]]);
    assert!(
        build_switching_basis(&feeds_ovf, &comp_ovf, Some(&pair_groups)).is_none(),
        "overflowing sum on sole group must fall back to ungrouped"
    );

    // 2. `State::Held` broadcast validation catches malformed non-representative
    //    `amperes` before representative `gross`, matching ungrouped precedence.
    let tech = Tech::new(gf180()).expect("gf180mcuD");
    let mut sketch = Sketch::default();
    let r0 = sketch.diffusion("a", rect(0, 0, 400, 400));
    let r1 = sketch.diffusion("a", rect(1000, 0, 1400, 400));
    sketch.add("m1", rect(0, 0, 3000, 400), "a");
    sketch.pin("a", "m1", rect(2600, 0, 3000, 400));
    let cell = sketch.cell();
    let rules = rules_of(&tech, &cell);
    let mut bad = entering(
        Some(vec![0.0, 1e-9, 2e-9]),
        &[
            (r0, vec![MA, -MA, MA]),
            (r1, vec![MA, -MA, MA, MA]), // bad length 4 on non-representative region r1
        ],
    );
    bad.gross.insert(r0, vec![MA, MA]); // bad length 2 on representative region r0
    let refs = [State::Held(&bad)];
    let err_base = measure_states(&cell, &[], &rules, &tech, 125.0, &refs, MeshSize::UNIT, 3.0)
        .expect_err("ungrouped must fail on region r1 amperes");
    let pair = RegionGroups::from_groups([vec![r0, r1]]);
    let err_grouped = measure_states_with_groups(
        &cell,
        &[],
        &rules,
        &tech,
        125.0,
        &refs,
        MeshSize::UNIT,
        3.0,
        Some(&pair),
    )
    .expect_err("grouped must fail identically on region r1 amperes");
    assert_eq!(format!("{err_grouped:?}"), format!("{err_base:?}"));
    assert!(
        matches!(&err_grouped, Refused::Raised(Raised::Value(msg)) if msg.contains("(4,)")),
        "expected amperes (4,) precedence before gross (2,), got {err_grouped:?}"
    );
}

/// Regression tests for the three subtle boundary conditions of switching RHS
/// grouping:
/// 1. Peak-direction certification fallback: a 600 nm m1 wire fed at one end
///    by 3 grouped regions (`[1, 1, 0, 0, 0]`) and 1 singleton (`[0, 0, -3, -3, 0]`)
///    at times `[0, 5, 6, 8, 10]` ties in exact ungrouped arithmetic (`3 * fl(1e6/600)`),
///    whereas the grouped response rounds to `5000.0 < 3 * fl(1e6/600)`. Peak
///    certification must fall back to ungrouped for that row and keep the exact
///    positive-direction bidirectional figure and over-limit verdict.
/// 2. 1 pA `FLOOR` cutoff: 6 identical regions carrying `1.6666666666666665e-13 A`
///    sum to `1e-12 A >= FLOOR` sequentially while `6.0 * v` rounds below `FLOOR`.
///    Exact-order fallback near `FLOOR` keeps the unpinned net active so `no_pin`
///    still flags the imbalance.
/// 3. Custom `Derive` with default `representative_reads_preserve_errors() == false`
///    receives full uncollapsed region slices, preserving storage-order error
///    precedence `[30, 20, 10]` when `[10, 30]` are grouped.
#[test]
fn switching_rhs_grouping_certifies_peak_ties_floor_cutoff_and_custom_derive_errors() {
    let tech = Tech::new(gf180()).expect("gf180mcuD");

    // 1. Exact peak-tie bidirectional verdict regression on a 600 nm m1 wire:
    //    four non-overlapping diffusions on a wide left pad (`2000 nm` wide so
    //    the pad carries lower current density than the bottleneck) feeding a
    //    single `600 nm` wide m1 bottleneck wire to the pin at its right end.
    //    Every cross-section of the `600 nm` wire carries the sum of all four
    //    regions (`r = 1e6 / 600`), so `3 * fl(1e6 / 600) > 5000.0`.
    let mut tie_sketch = Sketch::default();
    let mut tie_regs = Vec::new();
    for (x0, y0) in [(100, -700), (100, 100), (100, 900), (700, 100)] {
        tie_regs.push(tie_sketch.diffusion("a", rect(x0, y0, x0 + 400, y0 + 400)));
    }
    tie_sketch.add("m1", rect(0, -800, 1200, 1400), "a");
    tie_sketch.add("m1", rect(1200, 0, 4200, 600), "a");
    tie_sketch.pin("a", "m1", rect(3600, 0, 4200, 600));
    let tie_cell = tie_sketch.cell();
    let tie_rules = rules_of(&tech, &tie_cell);
    // Scale currents so peak on the 600 nm bottleneck is 2.5 mA/um:
    // positive-direction average is 1.3125 mA/um (> 1.0 bidirectional limit,
    // over-limit), while negative-direction average is 0.8125 mA/um (< 1.0,
    // which would hide the violation if grouped rounding flipped the peak),
    // and steady time average is 0.50 mA/um (< 0.67 steady limit).
    let scale = 0.5 * MA;
    let pos_wave = vec![scale, scale, 0.0, 0.0, 0.0];
    let neg_wave = vec![0.0, 0.0, -3.0 * scale, -3.0 * scale, 0.0];
    let tie_times = vec![0.0, 5e-9, 6e-9, 8e-9, 10e-9];
    let mut tie_sw = entering(
        Some(tie_times),
        &[
            (tie_regs[0], pos_wave.clone()),
            (tie_regs[1], pos_wave.clone()),
            (tie_regs[2], pos_wave),
            (tie_regs[3], neg_wave),
        ],
    );
    tie_sw.state = "sw".to_string();
    let tie_groups = RegionGroups::from_groups([vec![tie_regs[0], tie_regs[1], tie_regs[2]]]);
    let tie_ref = [State::Held(&tie_sw)];
    let (tie_base, tie_base_probs) = measure_states(
        &tie_cell,
        &[],
        &tie_rules,
        &tech,
        125.0,
        &tie_ref,
        MeshSize::UNIT,
        3.0,
    )
    .expect("ungrouped peak-tie");
    let (tie_grp, tie_grp_probs) = measure_states_with_options_and_groups(
        &tie_cell,
        &[],
        None,
        &tie_rules,
        &tech,
        125.0,
        &tie_ref,
        MeshSize::UNIT,
        3.0,
        NetworkBudgets::streaming(),
        SolveOptions {
            solve_chunk: Some(1),
            response_tile: Some(4),
        },
        Some(&tie_groups),
    )
    .expect("grouped peak-tie tiled");
    assert_eq!(tie_grp_probs, tie_base_probs);
    let m1_base = tie_base[0]
        .layers
        .iter()
        .find(|l| l.layer == "m1")
        .expect("m1 base");
    let m1_grp = tie_grp[0]
        .layers
        .iter()
        .find(|l| l.layer == "m1")
        .expect("m1 grouped");
    let bw = m1_base.worst.as_option().expect("base worst");
    let gw = m1_grp.worst.as_option().expect("grouped worst");
    assert_eq!(bw.figure, "bidirectional");
    assert_eq!(gw.figure, "bidirectional");
    assert!(
        !m1_base.over.is_empty(),
        "base must be over bidirectional limit"
    );
    assert_eq!(
        m1_grp.over.len(),
        m1_base.over.len(),
        "grouped fallback must keep the exact over-limit bidirectional verdict"
    );
    assert_eq!(
        gw.value_ma.to_bits(),
        bw.value_ma.to_bits(),
        "certified fallback must match ungrouped bidirectional figure bit-for-bit"
    );

    // Verify `response_tile_rows_with_budget` shrinks fallback chunk height
    // when live outer `found` bytes reduce the remaining response budget.
    let big_full =
        response_tile_rows_with_budget(100_000, 1_024, 4, 0, RESPONSE_BUDGET_BYTES, None);
    let big_quarter =
        response_tile_rows_with_budget(100_000, 1_024, 4, 0, RESPONSE_BUDGET_BYTES / 4, None);
    let tight_rows = response_tile_rows_with_budget(10_000, 1_024, 1, 0, 1024, None);
    assert!(
        big_quarter < big_full,
        "reduced remaining budget must shrink fallback chunk rows ({big_quarter} vs {big_full})"
    );
    assert_eq!(
        tight_rows, 4,
        "minimum LANES=4 floor when budget is exhausted"
    );

    // 2. 1 pA `FLOOR` cutoff on an unpinned net with 6 identical regions of
    //    `1.6666666666666665e-13 A` (`6.0 * v < 1e-12`, sequential sum == 1e-12).
    let mut floor_sketch = Sketch::default();
    let floor_regs: Vec<i64> = (0..6)
        .map(|i| floor_sketch.diffusion("a", rect(i * 600, 0, i * 600 + 400, 400)))
        .collect();
    floor_sketch.add("m1", rect(0, 0, 3600, 400), "a");
    // No pin -> `no_pin` must flag the 1 pA imbalance when net is kept.
    let floor_cell = floor_sketch.cell();
    let floor_rules = rules_of(&tech, &floor_cell);
    let v = 1.666_666_666_666_666_5e-13_f64;
    let floor_entries: Vec<(i64, Vec<f64>)> = floor_regs.iter().map(|&r| (r, vec![v, v])).collect();
    let mut floor_sw = entering(Some(vec![0.0, 1e-9]), &floor_entries);
    floor_sw.state = "sw".to_string();
    let floor_groups = RegionGroups::from_groups([floor_regs]);
    let floor_ref = [State::Held(&floor_sw)];
    let (floor_base_nets, floor_base_probs) = measure_states(
        &floor_cell,
        &[],
        &floor_rules,
        &tech,
        125.0,
        &floor_ref,
        MeshSize::UNIT,
        3.0,
    )
    .expect("ungrouped floor cutoff");
    let (floor_grp_nets, floor_grp_probs) = measure_states_with_groups(
        &floor_cell,
        &[],
        &floor_rules,
        &tech,
        125.0,
        &floor_ref,
        MeshSize::UNIT,
        3.0,
        Some(&floor_groups),
    )
    .expect("grouped floor cutoff");
    assert_eq!(floor_base_nets.len(), 1);
    assert_eq!(
        floor_grp_nets.len(),
        1,
        "net must not be dropped at 1 pA cutoff"
    );
    assert!(
        !floor_base_probs.is_empty(),
        "unpinned net must report no_pin imbalance"
    );
    assert_eq!(floor_grp_probs, floor_base_probs);

    // 3. Custom `Derive` without `representative_reads_preserve_errors()` opt-in:
    //    scans requested regions in storage order `[r2, r1, r0]`, raising Error A
    //    on `r0`/`r2` and Error B on `r1`. Grouping `[r0, r2]` keeps full slices
    //    for non-opt-in `Derive`, preserving Error A.
    struct StorageOrderDerive {
        r0: i64,
        r1: i64,
        r2: i64,
    }
    impl Derive for StorageOrderDerive {
        fn state(&self) -> &str {
            "sw"
        }
        fn condition(&self) -> &str {
            "tt"
        }
        fn points(&self) -> usize {
            2
        }
        fn times(&self) -> Result<Vec<f64>, Raised> {
            Ok(vec![0.0, 1e-9])
        }
        fn entered(&self) -> &[i64] {
            &[]
        }
        fn regions(&self, regions: &[i64]) -> Result<Derived, Raised> {
            for &stored in &[self.r2, self.r1, self.r0] {
                if regions.contains(&stored) {
                    if stored == self.r1 {
                        return Err(Raised::Value("error B".to_string()));
                    }
                    return Err(Raised::Value("error A".to_string()));
                }
            }
            Ok(Derived::default())
        }
        fn key(&self) -> usize {
            99
        }
    }

    let mut der_sketch = Sketch::default();
    let d0 = der_sketch.diffusion("a", rect(0, 0, 400, 400));
    let d1 = der_sketch.diffusion("a", rect(1000, 0, 1400, 400));
    let d2 = der_sketch.diffusion("a", rect(2000, 0, 2400, 400));
    der_sketch.add("m1", rect(0, 0, 3400, 400), "a");
    der_sketch.pin("a", "m1", rect(3000, 0, 3400, 400));
    let der_cell = der_sketch.cell();
    let der_rules = rules_of(&tech, &der_cell);
    let custom = StorageOrderDerive {
        r0: d0,
        r1: d1,
        r2: d2,
    };
    let der_groups = RegionGroups::from_groups([vec![d0, d2]]);
    let der_ref = [State::Derived(&custom)];
    let err_base = measure_states(
        &der_cell,
        &[],
        &der_rules,
        &tech,
        125.0,
        &der_ref,
        MeshSize::UNIT,
        3.0,
    )
    .expect_err("ungrouped custom Derive must fail");
    let err_grp = measure_states_with_groups(
        &der_cell,
        &[],
        &der_rules,
        &tech,
        125.0,
        &der_ref,
        MeshSize::UNIT,
        3.0,
        Some(&der_groups),
    )
    .expect_err("grouped non-opt-in Derive must fail identically");
    assert_eq!(format!("{err_grp:?}"), format!("{err_base:?}"));
    assert!(
        matches!(&err_grp, Refused::Raised(Raised::Value(msg)) if msg == "error A"),
        "expected storage-order error A, got {err_grp:?}"
    );
}

/// Wire cross-sections and cut arrays owned by a mirrored + rotated level-1
/// instance record `shapes` (including cuts!) and canonically sorted
/// `local_shapes` in the child's own top-cell frame via `checked_inverse()`;
/// mixed-holder cut arrays or cross-sections revert to parent (`instance == ""`).
#[test]
fn wire_and_cut_array_local_shapes_in_mirrored_and_rotated_child_frame() {
    let tech = Tech::new(gf180()).expect("gf180mcuD");
    let transform = Transform {
        x: 10_000,
        y: 20_000,
        rotation: 90,
        mirror: true,
    };
    let local_diff = rect(0, 0, 1200, 1200);
    let local_cuts = [
        rect(600, 600, 820, 820),
        rect(120, 120, 340, 340),
        rect(600, 120, 820, 340),
        rect(120, 600, 340, 820),
    ];
    let local_m1 = rect(0, 0, 3200, 1200);
    let local_pin = rect(2800, 0, 3200, 1200);

    let mut sketch = Sketch::default();
    let region = sketch.add("diff", transform.rect(&local_diff), "a");
    sketch.add("nplus", transform.rect(&local_diff), "");
    for cut in &local_cuts {
        sketch.add("contact", transform.rect(cut), "a");
    }
    sketch.add("m1", transform.rect(&local_m1), "a");
    sketch.pin("a", "m1", transform.rect(&local_pin));
    let cell = sketch.cell();
    let rules = rules_of(&tech, &cell);
    let held = vec![("X1".to_string(), "child_a".to_string()); cell.shapes.len()];
    let transforms: HashMap<String, Transform> =
        [("X1".to_string(), transform)].into_iter().collect();
    let state = entering(None, &[(region, vec![5.0 * MA])]);
    let refs = [State::Held(&state)];

    let (nets, problems) = measure_states_with_transforms_and_groups(
        &cell,
        &held,
        Some(&transforms),
        &rules,
        &tech,
        125.0,
        &refs,
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("child-owned wire and cut array");
    assert!(problems.is_empty(), "{problems:?}");
    let net = &nets[0];

    let contact = net
        .layers
        .iter()
        .find(|l| l.layer == "contact")
        .expect("contact layer");
    let expected_cuts: Vec<ProtoRect> = {
        let mut sorted = local_cuts.to_vec();
        sorted.sort_unstable();
        sorted
            .into_iter()
            .map(|r| ProtoRect {
                x0: r.x0,
                y0: r.y0,
                x1: r.x1,
                y1: r.y1,
                ..Default::default()
            })
            .collect()
    };
    assert_eq!(contact.worst.instance, "X1");
    assert_eq!(contact.worst.instance_net, "child_a");
    assert_eq!(contact.worst.cuts, 4);
    assert_eq!(contact.worst.shapes.len(), 4);
    assert!(contact.worst.local_shapes.is_empty());
    assert!(contact.worst.local_span.as_option().is_none());
    assert!(!contact.over.is_empty());
    assert_eq!(contact.over[0].shapes.len(), 4);
    assert_eq!(contact.over[0].local_shapes, expected_cuts);
    assert!(contact.over[0].local_span.as_option().is_none());

    let m1 = net
        .layers
        .iter()
        .find(|l| l.layer == "m1")
        .expect("m1 layer");
    let expected_m1 = vec![ProtoRect {
        x0: local_m1.x0,
        y0: local_m1.y0,
        x1: local_m1.x1,
        y1: local_m1.y1,
        ..Default::default()
    }];
    assert_eq!(m1.worst.instance, "X1");
    assert_eq!(m1.worst.instance_net, "child_a");
    assert!(m1.worst.local_shapes.is_empty());
    assert!(m1.worst.local_span.as_option().is_none());
    assert!(!m1.over.is_empty());
    assert_eq!(m1.over[0].local_shapes, expected_m1);
    assert!(m1.over[0].local_span.as_option().is_some());

    // Mixed holder on one cut of the 2x2 array: whole array belongs to parent (""),
    // and local_shapes are recorded on `over` in the top-cell frame, sorted canonically.
    let mut mixed_held = held;
    mixed_held[2] = (String::new(), String::new());
    let (mixed_nets, _) = measure_states_with_transforms_and_groups(
        &cell,
        &mixed_held,
        Some(&transforms),
        &rules,
        &tech,
        125.0,
        &refs,
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("mixed-holder cut array");
    let mixed_contact = mixed_nets[0]
        .layers
        .iter()
        .find(|l| l.layer == "contact")
        .expect("mixed contact layer");
    assert_eq!(mixed_contact.worst.instance, "");
    assert_eq!(mixed_contact.worst.instance_net, "");
    assert!(mixed_contact.worst.local_shapes.is_empty());
    let expected_top_cuts: Vec<ProtoRect> = {
        let mut sorted: Vec<Rect> = local_cuts.iter().map(|r| transform.rect(r)).collect();
        sorted.sort_unstable();
        sorted
            .into_iter()
            .map(|r| ProtoRect {
                x0: r.x0,
                y0: r.y0,
                x1: r.x1,
                y1: r.y1,
                ..Default::default()
            })
            .collect()
    };
    assert!(!mixed_contact.over.is_empty());
    assert_eq!(mixed_contact.over[0].instance, "");
    assert_eq!(mixed_contact.over[0].instance_net, "");
    assert_eq!(mixed_contact.over[0].local_shapes, expected_top_cuts);
}

#[test]
fn transform_span_exact_across_all_d4_transforms() {
    let spans = [
        Span::Axis {
            axis: Axis::X,
            at: 250.5,
            low: -120,
            high: 640,
        },
        Span::Axis {
            axis: Axis::Y,
            at: -310.25,
            low: 100,
            high: 900,
        },
        Span::Axis {
            axis: Axis::X,
            at: 0.0,
            low: 0,
            high: 400,
        },
        Span::Diagonal {
            x0: 100,
            y0: 500,
            x1: 700,
            y1: 200,
        },
    ];
    for mirror in [false, true] {
        for rotation in [0, 90, 180, 270] {
            let transform = Transform {
                x: 12_345,
                y: -67_890,
                rotation,
                mirror,
            };
            let inv = transform.checked_inverse().expect("invertible");
            for &local in &spans {
                let forward = transform_span(local, &transform).expect("forward");
                let placed = match forward.axis.as_str() {
                    "x" => Span::Axis {
                        axis: Axis::X,
                        at: forward.at_nm,
                        low: forward.low_nm,
                        high: forward.high_nm,
                    },
                    "y" => Span::Axis {
                        axis: Axis::Y,
                        at: forward.at_nm,
                        low: forward.low_nm,
                        high: forward.high_nm,
                    },
                    "diagonal" => Span::Diagonal {
                        x0: forward.x0_nm,
                        y0: forward.y0_nm,
                        x1: forward.x1_nm,
                        y1: forward.y1_nm,
                    },
                    other => panic!("unexpected axis {other}"),
                };
                let recovered = transform_span(placed, &inv).expect("recovered");
                assert_eq!(
                    recovered,
                    span_proto(local),
                    "mirror={mirror}, rotation={rotation}, local={local:?}"
                );
            }
        }
    }
}

/// When `first_named` and `first_worst` diverge across a child/parent boundary
/// (for both a wire layer and a cut layer), display fields stay the named
/// place's while provenance (`instance`, `instance_net`), `local_shapes`,
/// `local_span`, and `judged_figure` follow the judged section/cut — and an
/// over-limit straight run spanning child and parent belongs to the parent.
#[test]
fn tied_named_and_judged_across_child_and_parent_attribute_to_judged() {
    use crate::{Cut, Shape};

    let transform = Transform {
        x: 10_000,
        y: 20_000,
        rotation: 90,
        mirror: true,
    };
    let local_m1 = rect(0, 0, 1200, 400);
    let child_m1_top = transform.rect(&local_m1);
    let parent_m1_top = rect(0, 0, 1200, 400);
    let child_cut_local = rect(200, 100, 420, 320);
    let child_cut_top = transform.rect(&child_cut_local);
    let parent_cut_top = rect(200, 100, 420, 320);

    let cell = Cell {
        shapes: vec![
            Shape {
                layer: "m1".into(),
                rect: child_m1_top,
                net: "a".into(),
            },
            Shape {
                layer: "m1".into(),
                rect: parent_m1_top,
                net: "a".into(),
            },
            Shape {
                layer: "contact".into(),
                rect: child_cut_top,
                net: "a".into(),
            },
            Shape {
                layer: "contact".into(),
                rect: parent_cut_top,
                net: "a".into(),
            },
        ],
        pins: vec![],
        faces: vec![],
    };
    let child_sec_span = Span::Axis {
        axis: Axis::Y,
        at: (child_m1_top.y0 + child_m1_top.y1) as f64 / 2.0,
        low: child_m1_top.x0,
        high: child_m1_top.x1,
    };
    let parent_sec_span = Span::Axis {
        axis: Axis::X,
        at: 600.0,
        low: 0,
        high: 400,
    };
    let network = Network {
        net: "a".to_string(),
        shapes: [("m1".to_string(), vec![0, 1])].into_iter().collect(),
        sections: vec![
            Section::new("m1", child_sec_span),
            Section::new("m1", parent_sec_span),
        ],
        cuts: vec![
            Cut {
                layer: "contact".to_string(),
                below: "diff".to_string(),
                implant: String::new(),
                x_nm: (child_cut_top.x0 + child_cut_top.x1) as f64 / 2.0,
                y_nm: (child_cut_top.y0 + child_cut_top.y1) as f64 / 2.0,
                shapes: vec![2],
            },
            Cut {
                layer: "contact".to_string(),
                below: "diff".to_string(),
                implant: String::new(),
                x_nm: 310.0,
                y_nm: 210.0,
                shapes: vec![3],
            },
        ],
        ..Default::default()
    };
    let owners = vec![
        ("X1".to_string(), "child_a".to_string()),
        (String::new(), String::new()),
        ("X1".to_string(), "child_a".to_string()),
        (String::new(), String::new()),
    ];
    let transforms: HashMap<String, Transform> =
        [("X1".to_string(), transform)].into_iter().collect();
    let drawn = Drawn::with_transforms(&network, &cell, &owners, &transforms);

    // Non-over near tie: index 0 (child X1, DC) is named first within TIES
    // (1e-6), while index 1 (parent "", RMS) is judged worst past ROUNDING
    // (1e-9): 0.8 vs 0.8 * (1 + 1e-7).
    let mut worst = Worst {
        section: Store::of(2).expect("section store"),
        cut: Store::of(2).expect("cut store"),
        by: vec![
            (0, "typical", "the pin".to_string(), 0),
            (0, "typical", "the pin".to_string(), 1),
        ],
    };
    let ones = [1.0, 1.0];
    let dc_vals = [0.8, 0.0];
    let rms_vals = [0.0, 0.8 * (1.0 + 1e-7)];
    for store in [&mut worst.section, &mut worst.cut] {
        store
            .record(
                worst::Matrix {
                    values: &dc_vals,
                    rows: 2,
                    columns: 1,
                },
                worst::Matrix {
                    values: &ones,
                    rows: 2,
                    columns: 1,
                },
                0,
            )
            .expect("dc");
        store
            .record(
                worst::Matrix {
                    values: &rms_vals,
                    rows: 2,
                    columns: 1,
                },
                worst::Matrix {
                    values: &ones,
                    rows: 2,
                    columns: 1,
                },
                1,
            )
            .expect("rms");
    }

    let found = layers(&network, &worst, &drawn, &held(&on())).expect("layers");
    let m1 = found.iter().find(|l| l.layer == "m1").expect("m1");
    let w = m1.worst.as_option().expect("m1 worst");
    // Display fields stay named (index 0, child X1's top-cell coordinates & DC figure).
    let (named_x, named_y) = network.sections[0].middle();
    assert_eq!((w.x_um, w.y_um), (named_x / 1000.0, named_y / 1000.0));
    assert_eq!(w.figure, FIGURE_NAMES[0]);
    assert_eq!(w.shapes, vec![child_m1_top.to_string()]);
    // Provenance and judged_figure come from judged (index 1, parent "", RMS);
    // `local_shapes` and `local_span` are omitted on `worst` (emitted on `over` only).
    assert_eq!(w.instance, "");
    assert_eq!(w.instance_net, "");
    assert_eq!(w.judged_figure.as_deref(), Some(FIGURE_NAMES[1]));
    assert!(w.local_shapes.is_empty());
    assert!(w.local_span.as_option().is_none());

    let contact = found
        .iter()
        .find(|l| l.layer == "contact")
        .expect("contact");
    let cw = contact.worst.as_option().expect("contact worst");
    assert_eq!(cw.figure, FIGURE_NAMES[0]);
    assert_eq!(cw.shapes, vec![child_cut_top.to_string()]);
    assert_eq!(cw.instance, "");
    assert_eq!(cw.instance_net, "");
    assert_eq!(cw.judged_figure.as_deref(), Some(FIGURE_NAMES[1]));
    assert!(cw.local_shapes.is_empty());
    assert!(cw.local_span.as_option().is_none());

    // Over-limit straight run spanning child "X1" (left half) and parent ""
    // (right half): even when both named and judged are in child "X1", the
    // whole run crosses the boundary so holder is "" and atoms on `over` are top-frame.
    let split_cell = Cell {
        shapes: vec![
            Shape {
                layer: "m1".into(),
                rect: rect(0, 0, 1000, 400),
                net: "a".into(),
            },
            Shape {
                layer: "m1".into(),
                rect: rect(1000, 0, 2000, 400),
                net: "a".into(),
            },
        ],
        pins: vec![],
        faces: vec![],
    };
    let split_net = Network {
        net: "a".to_string(),
        shapes: [("m1".to_string(), vec![0, 1])].into_iter().collect(),
        sections: vec![
            Section::new(
                "m1",
                Span::Axis {
                    axis: Axis::X,
                    at: 400.0,
                    low: 0,
                    high: 400,
                },
            ),
            Section::new(
                "m1",
                Span::Axis {
                    axis: Axis::X,
                    at: 1600.0,
                    low: 0,
                    high: 400,
                },
            ),
        ],
        ..Default::default()
    };
    let split_owners = vec![
        ("X1".to_string(), "child_a".to_string()),
        (String::new(), String::new()),
    ];
    let split_drawn = Drawn::with_transforms(&split_net, &split_cell, &split_owners, &transforms);
    let split_worst = kept_each(&split_net, &[2.5, 1.5], 0.0);
    let split_found = layers(&split_net, &split_worst, &split_drawn, &held(&on())).expect("split");
    assert_eq!(split_found.len(), 1);
    assert_eq!(split_found[0].over.len(), 1);
    let split_w = split_found[0].worst.as_option().expect("worst");
    assert_eq!(split_w.instance, "");
    assert_eq!(split_w.instance_net, "");
    assert!(split_w.local_shapes.is_empty());
    assert!(split_w.local_span.as_option().is_none());
    let split_over = &split_found[0].over[0];
    assert_eq!(split_over.instance, "");
    assert_eq!(split_over.instance_net, "");
    assert_eq!(
        split_over.local_shapes,
        vec![ProtoRect {
            x0: 0,
            y0: 0,
            x1: 1000,
            y1: 400,
            ..Default::default()
        }]
    );
    assert_eq!(
        split_over.local_span.as_option().cloned(),
        Some(span_proto(split_net.sections[0].span()))
    );

    // Over-limit near tie within a single straight run: named is section 0 (DC)
    // and judged is section 1 (RMS); `over[0]` keeps named display fields while
    // recording `judged`'s `local_shapes`, `local_span`, and `judged_figure`.
    let mut tied_over_worst = Worst {
        section: Store::of(2).expect("section store"),
        cut: Store::of(0).expect("cut store"),
        by: vec![
            (0, "typical", "the pin".to_string(), 0),
            (0, "typical", "the pin".to_string(), 1),
        ],
    };
    let over_dc = [2.0, 0.0];
    let over_rms = [0.0, 2.0 * (1.0 + 1e-7)];
    tied_over_worst
        .section
        .record(
            worst::Matrix {
                values: &over_dc,
                rows: 2,
                columns: 1,
            },
            worst::Matrix {
                values: &ones,
                rows: 2,
                columns: 1,
            },
            0,
        )
        .expect("over dc");
    tied_over_worst
        .section
        .record(
            worst::Matrix {
                values: &over_rms,
                rows: 2,
                columns: 1,
            },
            worst::Matrix {
                values: &ones,
                rows: 2,
                columns: 1,
            },
            1,
        )
        .expect("over rms");
    let tied_over =
        layers(&split_net, &tied_over_worst, &split_drawn, &held(&on())).expect("tied over");
    assert_eq!(tied_over[0].over.len(), 1);
    let to = &tied_over[0].over[0];
    assert_eq!(to.figure, FIGURE_NAMES[0]);
    assert_eq!(to.judged_figure.as_deref(), Some(FIGURE_NAMES[1]));
    assert_eq!(to.shapes, vec![rect(0, 0, 1000, 400).to_string()]);
    assert_eq!(
        to.local_shapes,
        vec![ProtoRect {
            x0: 1000,
            y0: 0,
            x1: 2000,
            y1: 400,
            ..Default::default()
        }]
    );
    assert_eq!(
        to.local_span.as_option().cloned(),
        Some(span_proto(split_net.sections[1].span()))
    );
    assert!(tied_over[0].worst.local_shapes.is_empty());
    assert!(tied_over[0].worst.local_span.as_option().is_none());
}

/// Two distinct over-limit cross-sections passing through the same single drawn
/// metal rectangle share `local_shapes` yet carry distinct `local_span`s in the
/// child's frame matching the standalone child measurement.
#[test]
fn distinct_cross_sections_through_one_rectangle_have_distinct_local_spans() {
    let tech = Tech::new(gf180()).expect("gf180mcuD");
    // Single m1 rectangle with current entering at bottom-left and exiting at
    // top-right so both Axis::X and Axis::Y cross-sections exceed the limit
    // through the exact same drawn rectangle.
    let local_m1 = rect(0, 0, 1200, 1200);
    let local_diff = rect(0, 0, 400, 400);
    let local_cut = rect(90, 90, 310, 310);
    let local_pin = rect(800, 800, 1200, 1200);

    let build = |t: Option<Transform>| {
        let map = |r: Rect| t.map_or(r, |tr| tr.rect(&r));
        let mut sketch = Sketch::default();
        let region = sketch.add("diff", map(local_diff), "a");
        sketch.add("nplus", map(local_diff), "");
        sketch.add("contact", map(local_cut), "a");
        sketch.add("m1", map(local_m1), "a");
        sketch.pin("a", "m1", map(local_pin));
        (sketch.cell(), region)
    };

    let (standalone_cell, standalone_region) = build(None);
    let standalone_rules = rules_of(&tech, &standalone_cell);
    let standalone_state = entering(None, &[(standalone_region, vec![10.0 * MA])]);
    let standalone_refs = [State::Held(&standalone_state)];
    let empty_transforms: HashMap<String, Transform> = HashMap::new();
    let (standalone_nets, standalone_problems) = measure_states_with_transforms_and_groups(
        &standalone_cell,
        &[],
        Some(&empty_transforms),
        &standalone_rules,
        &tech,
        125.0,
        &standalone_refs,
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("standalone");
    assert!(standalone_problems.is_empty(), "{standalone_problems:?}");
    let standalone_m1 = standalone_nets[0]
        .layers
        .iter()
        .find(|l| l.layer == "m1")
        .expect("standalone m1");
    assert_eq!(
        standalone_m1.over.len(),
        2,
        "orthogonal X and Y cross-sections through one m1 rectangle form two distinct over-limit wires"
    );

    let transform = Transform {
        x: 15_000,
        y: -8_000,
        rotation: 90,
        mirror: true,
    };
    let (placed_cell, placed_region) = build(Some(transform));
    let placed_rules = rules_of(&tech, &placed_cell);
    let placed_state = entering(None, &[(placed_region, vec![10.0 * MA])]);
    let placed_refs = [State::Held(&placed_state)];
    let held = vec![("X1".to_string(), "child_a".to_string()); placed_cell.shapes.len()];
    let transforms: HashMap<String, Transform> =
        [("X1".to_string(), transform)].into_iter().collect();
    let (placed_nets, placed_problems) = measure_states_with_transforms_and_groups(
        &placed_cell,
        &held,
        Some(&transforms),
        &placed_rules,
        &tech,
        125.0,
        &placed_refs,
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("placed");
    assert!(placed_problems.is_empty(), "{placed_problems:?}");
    let placed_m1 = placed_nets[0]
        .layers
        .iter()
        .find(|l| l.layer == "m1")
        .expect("placed m1");
    assert_eq!(placed_m1.over.len(), 2);

    let expected_m1 = vec![ProtoRect {
        x0: local_m1.x0,
        y0: local_m1.y0,
        x1: local_m1.x1,
        y1: local_m1.y1,
        ..Default::default()
    }];
    assert_eq!(placed_m1.over[0].instance, "X1");
    assert_eq!(placed_m1.over[1].instance, "X1");
    assert_eq!(placed_m1.over[0].local_shapes, expected_m1);
    assert_eq!(placed_m1.over[1].local_shapes, expected_m1);
    let span0 = placed_m1.over[0]
        .local_span
        .as_option()
        .expect("span 0")
        .clone();
    let span1 = placed_m1.over[1]
        .local_span
        .as_option()
        .expect("span 1")
        .clone();
    assert_ne!(
        span0, span1,
        "two cross-sections through the same drawn rectangle must carry distinct local_span"
    );
    let span_key = |s: &CrossSectionSpan| {
        (
            s.axis.clone(),
            s.at_nm.to_bits(),
            s.low_nm,
            s.high_nm,
            s.x0_nm,
            s.y0_nm,
            s.x1_nm,
            s.y1_nm,
        )
    };
    let mut placed_spans = vec![span0, span1];
    placed_spans.sort_by_key(span_key);
    let mut standalone_spans: Vec<CrossSectionSpan> = standalone_m1
        .over
        .iter()
        .map(|w| w.local_span.as_option().expect("standalone span").clone())
        .collect();
    standalone_spans.sort_by_key(span_key);
    assert_eq!(placed_spans, standalone_spans);
}

/// When `transforms` is supplied but omits the child instance or its transform
/// cannot be inverted, `instance` and `instance_net` are cleared and
/// `local_shapes` / `local_span` stay in the top-cell frame.
#[test]
fn missing_or_uninvertible_transform_clears_child_holder_and_keeps_top_frame() {
    let tech = Tech::new(gf180()).expect("gf180mcuD");
    let transform = Transform {
        x: 10_000,
        y: 20_000,
        rotation: 90,
        mirror: true,
    };
    let local_diff = rect(0, 0, 1200, 1200);
    let local_cut = rect(490, 490, 710, 710);
    let local_m1 = rect(0, 0, 3200, 1200);
    let local_pin = rect(2800, 0, 3200, 1200);

    let mut sketch = Sketch::default();
    let region = sketch.add("diff", transform.rect(&local_diff), "a");
    sketch.add("nplus", transform.rect(&local_diff), "");
    sketch.add("contact", transform.rect(&local_cut), "a");
    sketch.add("m1", transform.rect(&local_m1), "a");
    sketch.pin("a", "m1", transform.rect(&local_pin));
    let cell = sketch.cell();
    let rules = rules_of(&tech, &cell);
    let held = vec![("X1".to_string(), "child_a".to_string()); cell.shapes.len()];
    let state = entering(None, &[(region, vec![5.0 * MA])]);
    let refs = [State::Held(&state)];

    let top_m1 = transform.rect(&local_m1);
    let top_cut = transform.rect(&local_cut);
    let expected_top_m1 = vec![ProtoRect {
        x0: top_m1.x0,
        y0: top_m1.y0,
        x1: top_m1.x1,
        y1: top_m1.y1,
        ..Default::default()
    }];
    let expected_top_cut = vec![ProtoRect {
        x0: top_cut.x0,
        y0: top_cut.y0,
        x1: top_cut.x1,
        y1: top_cut.y1,
        ..Default::default()
    }];

    let uninvertible: HashMap<String, Transform> = [(
        "X1".to_string(),
        Transform {
            x: i64::MIN,
            y: 0,
            rotation: 0,
            mirror: false,
        },
    )]
    .into_iter()
    .collect();
    let missing: HashMap<String, Transform> = HashMap::new();

    for (label, transforms) in [("missing", &missing), ("uninvertible", &uninvertible)] {
        let (nets, problems) = measure_states_with_transforms_and_groups(
            &cell,
            &held,
            Some(transforms),
            &rules,
            &tech,
            125.0,
            &refs,
            MeshSize::UNIT,
            3.0,
            None,
        )
        .expect(label);
        assert!(problems.is_empty(), "{label}: {problems:?}");
        let m1 = nets[0].layers.iter().find(|l| l.layer == "m1").expect("m1");
        assert!(!m1.over.is_empty(), "{label}");
        let m1_w = m1.worst.as_option().expect("m1 worst");
        assert_eq!(m1_w.instance, "", "{label}");
        assert_eq!(m1_w.instance_net, "", "{label}");
        assert!(m1_w.local_shapes.is_empty(), "{label}");
        assert!(m1_w.local_span.as_option().is_none(), "{label}");
        let m1_o = &m1.over[0];
        assert_eq!(m1_o.instance, "", "{label}");
        assert_eq!(m1_o.instance_net, "", "{label}");
        assert_eq!(m1_o.local_shapes, expected_top_m1, "{label}");
        let span = m1_o.local_span.as_option().expect("top-frame span");
        assert_eq!(span.axis, "y", "{label}: rotated 90 degrees in top frame");

        let contact = nets[0]
            .layers
            .iter()
            .find(|l| l.layer == "contact")
            .expect("contact");
        assert!(!contact.over.is_empty(), "{label}");
        let c_w = contact.worst.as_option().expect("contact worst");
        assert_eq!(c_w.instance, "", "{label}");
        assert_eq!(c_w.instance_net, "", "{label}");
        assert!(c_w.local_shapes.is_empty(), "{label}");
        let c_o = &contact.over[0];
        assert_eq!(c_o.instance, "", "{label}");
        assert_eq!(c_o.instance_net, "", "{label}");
        assert_eq!(c_o.local_shapes, expected_top_cut, "{label}");
    }
}

/// `Section::exact_at` is transformed in exact rational integer arithmetic
/// before serialization so large translations (past 2^53 nm where world `f64`
/// collapses) and non-binary rationals (e.g. `1/3 nm`) match standalone child
/// atoms bit-for-bit across all 8 D4 transforms, while overflow clears holder.
#[test]
fn exact_at_preserved_across_large_translation_and_rational_d4_transforms() {
    use crate::mesh::ExactWorldCoord;

    let shift: i64 = 1i64 << 54;
    let local_rect = rect(-100, -100, 1200, 600);
    let local_cases = [
        (
            Axis::X,
            ExactWorldCoord {
                floor: 100,
                rem: 1,
                den: 3,
            },
            -100i64,
            600i64,
        ),
        (
            Axis::Y,
            ExactWorldCoord {
                floor: -25,
                rem: 2,
                den: 7,
            },
            -100i64,
            1200i64,
        ),
        (
            Axis::X,
            ExactWorldCoord {
                floor: 0,
                rem: 0,
                den: 1,
            },
            -100i64,
            600i64,
        ),
    ];

    // 1. Every D4 transform at a shift past 2^53 nm recovers standalone
    //    `CrossSectionSpan` bit-for-bit (both exact fields and `at_nm`), even
    //    though the world-frame `f64` loses fractional and unit precision.
    for mirror in [false, true] {
        for rotation in [0, 90, 180, 270] {
            let transform = Transform {
                x: shift,
                y: -shift,
                rotation,
                mirror,
            };
            let inv = transform.checked_inverse().expect("invertible");
            let top_rect = transform.rect(&local_rect);
            let transforms: HashMap<String, Transform> =
                [("X1".to_string(), transform)].into_iter().collect();

            for &(axis, local_exact, low, high) in &local_cases {
                let local_span = Span::Axis {
                    axis,
                    at: local_exact.to_f64(),
                    low,
                    high,
                };
                let (top_axis, top_exact) =
                    transform_exact_axis(axis, local_exact, &transform).expect("forward exact");
                let top_proto =
                    transform_span_exact(local_span, Some(local_exact), &transform).expect("top");
                // Confirm the world f64 has lost the fractional part at 2^54 nm.
                if local_exact.rem != 0 {
                    assert_eq!(
                        top_proto.at_nm,
                        top_proto.at_nm.trunc(),
                        "at 2^54 nm, world f64 has lost fractional precision"
                    );
                }
                let top_span = Span::Axis {
                    axis: top_axis,
                    at: top_proto.at_nm,
                    low: top_proto.low_nm,
                    high: top_proto.high_nm,
                };

                // Standalone report via `layers(...)`.
                let standalone_cell = Cell {
                    shapes: vec![crate::Shape {
                        layer: "m1".into(),
                        rect: local_rect,
                        net: "a".into(),
                    }],
                    pins: vec![],
                    faces: vec![],
                };
                let standalone_net = Network {
                    net: "a".to_string(),
                    shapes: [("m1".to_string(), vec![0])].into_iter().collect(),
                    sections: vec![Section {
                        layer: "m1".to_string(),
                        span: local_span,
                        exact_at: Some(local_exact),
                    }],
                    ..Default::default()
                };
                let empty_transforms: HashMap<String, Transform> = HashMap::new();
                let standalone_drawn = Drawn::with_transforms(
                    &standalone_net,
                    &standalone_cell,
                    &[],
                    &empty_transforms,
                );
                let standalone_layers = layers(
                    &standalone_net,
                    &kept(&standalone_net, 2.0, 0.0),
                    &standalone_drawn,
                    &held(&on()),
                )
                .expect("standalone layers");
                assert!(standalone_layers[0].worst.local_span.as_option().is_none());
                assert!(standalone_layers[0].worst.local_shapes.is_empty());
                let standalone_span = standalone_layers[0].over[0]
                    .local_span
                    .as_option()
                    .expect("standalone span")
                    .clone();
                assert_eq!(standalone_span.at_floor_nm, local_exact.floor as i64);
                assert_eq!(standalone_span.at_rem, local_exact.rem as u64);
                assert_eq!(standalone_span.at_den, local_exact.den as u64);

                // Placed child report via `layers(...)`.
                let placed_cell = Cell {
                    shapes: vec![crate::Shape {
                        layer: "m1".into(),
                        rect: top_rect,
                        net: "a".into(),
                    }],
                    pins: vec![],
                    faces: vec![],
                };
                let placed_net = Network {
                    net: "a".to_string(),
                    shapes: [("m1".to_string(), vec![0])].into_iter().collect(),
                    sections: vec![Section {
                        layer: "m1".to_string(),
                        span: top_span,
                        exact_at: Some(top_exact),
                    }],
                    ..Default::default()
                };
                let owners = vec![("X1".to_string(), "child_a".to_string())];
                let placed_drawn =
                    Drawn::with_transforms(&placed_net, &placed_cell, &owners, &transforms);
                let placed_layers = layers(
                    &placed_net,
                    &kept(&placed_net, 2.0, 0.0),
                    &placed_drawn,
                    &held(&on()),
                )
                .expect("placed layers");
                let placed_worst = placed_layers[0].worst.as_option().expect("placed worst");
                assert_eq!(placed_worst.instance, "X1");
                assert_eq!(placed_worst.instance_net, "child_a");
                assert!(placed_worst.local_span.as_option().is_none());
                assert!(placed_worst.local_shapes.is_empty());
                let placed_over = &placed_layers[0].over[0];
                assert_eq!(placed_over.instance, "X1");
                assert_eq!(placed_over.instance_net, "child_a");
                let placed_span = placed_over
                    .local_span
                    .as_option()
                    .expect("placed span")
                    .clone();
                assert_eq!(
                    placed_span, standalone_span,
                    "mirror={mirror}, rotation={rotation}, axis={axis:?}, local_exact={local_exact:?}"
                );
                assert_eq!(
                    placed_span.at_nm.to_bits(),
                    standalone_span.at_nm.to_bits(),
                    "at_nm must match standalone bit-for-bit"
                );
                let _ = inv;
            }
        }
    }

    // 2. Overflow in exact coordinate inverse transform (floor past i64 or
    //    denominator past u64) conservatively clears child holder and keeps
    //    top-frame atoms.
    let overflow_cell = Cell {
        shapes: vec![crate::Shape {
            layer: "m1".into(),
            rect: local_rect,
            net: "a".into(),
        }],
        pins: vec![],
        faces: vec![],
    };
    let identity_transforms: HashMap<String, Transform> = [(
        "X1".to_string(),
        Transform {
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        },
    )]
    .into_iter()
    .collect();
    let owners = vec![("X1".to_string(), "child_a".to_string())];
    for bad_exact in [
        ExactWorldCoord {
            floor: i128::from(i64::MAX) + 10,
            rem: 1,
            den: 3,
        },
        ExactWorldCoord {
            floor: 100,
            rem: 1,
            den: u128::from(u64::MAX) + 1,
        },
    ] {
        let net = Network {
            net: "a".to_string(),
            shapes: [("m1".to_string(), vec![0])].into_iter().collect(),
            sections: vec![Section {
                layer: "m1".to_string(),
                span: Span::Axis {
                    axis: Axis::X,
                    at: 100.0,
                    low: 0,
                    high: 600,
                },
                exact_at: Some(bad_exact),
            }],
            ..Default::default()
        };
        let drawn = Drawn::with_transforms(&net, &overflow_cell, &owners, &identity_transforms);
        let found = layers(&net, &kept(&net, 2.0, 0.0), &drawn, &held(&on())).expect("overflow");
        let w = found[0].worst.as_option().expect("worst");
        assert_eq!(w.instance, "");
        assert_eq!(w.instance_net, "");
        assert!(w.local_span.as_option().is_none());
        let o = &found[0].over[0];
        assert_eq!(o.instance, "");
        assert_eq!(o.instance_net, "");
        assert_eq!(o.local_span.as_option().expect("span").at_den, 0);
    }

    // 3. End-to-end meshed measurement translated by 2^50 nm (pure translation,
    //    90° rotation, and 90° rotation + mirror) matches standalone child
    //    `local_shapes` and `local_span` (including exact rational fields)
    //    bit-for-bit.
    let tech = Tech::new(gf180()).expect("gf180mcuD");
    let build_meshed = |t: Option<Transform>| {
        let map = |r: Rect| t.map_or(r, |tr| tr.rect(&r));
        let mut sketch = Sketch::default();
        let region = sketch.add("diff", map(rect(0, 0, 400, 400)), "a");
        sketch.add("nplus", map(rect(0, 0, 400, 400)), "");
        sketch.add("contact", map(rect(90, 90, 310, 310)), "a");
        sketch.add("m1", map(rect(0, 0, 2000, 400)), "a");
        sketch.pin("a", "m1", map(rect(1600, 0, 2000, 400)));
        (sketch.cell(), region)
    };
    let (s_cell, s_region) = build_meshed(None);
    let s_state = entering(None, &[(s_region, vec![5.0 * MA])]);
    let s_refs = [State::Held(&s_state)];
    let empty_t: HashMap<String, Transform> = HashMap::new();
    let (s_nets, s_probs) = measure_states_with_transforms_and_groups(
        &s_cell,
        &[],
        Some(&empty_t),
        &rules_of(&tech, &s_cell),
        &tech,
        125.0,
        &s_refs,
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("standalone meshed");
    assert!(s_probs.is_empty(), "{s_probs:?}");
    let s_m1 = s_nets[0]
        .layers
        .iter()
        .find(|l| l.layer == "m1")
        .expect("s m1");

    for big_transform in [
        Transform {
            x: 1i64 << 50,
            y: -(1i64 << 50),
            rotation: 0,
            mirror: false,
        },
        Transform {
            x: 1i64 << 50,
            y: -(1i64 << 50),
            rotation: 90,
            mirror: false,
        },
        Transform {
            x: 1i64 << 50,
            y: -(1i64 << 50),
            rotation: 90,
            mirror: true,
        },
    ] {
        let (p_cell, p_region) = build_meshed(Some(big_transform));
        let p_state = entering(None, &[(p_region, vec![5.0 * MA])]);
        let p_refs = [State::Held(&p_state)];
        let p_held = vec![("X1".to_string(), "child_a".to_string()); p_cell.shapes.len()];
        let p_t: HashMap<String, Transform> =
            [("X1".to_string(), big_transform)].into_iter().collect();
        let (p_nets, p_probs) = measure_states_with_transforms_and_groups(
            &p_cell,
            &p_held,
            Some(&p_t),
            &rules_of(&tech, &p_cell),
            &tech,
            125.0,
            &p_refs,
            MeshSize::UNIT,
            3.0,
            None,
        )
        .expect("placed meshed");
        assert!(p_probs.is_empty(), "{p_probs:?}");

        let p_m1 = p_nets[0]
            .layers
            .iter()
            .find(|l| l.layer == "m1")
            .expect("p m1");
        assert_eq!(p_m1.worst.instance, "X1");
        assert!(p_m1.worst.local_shapes.is_empty());
        assert!(p_m1.worst.local_span.as_option().is_none());
        assert!(!p_m1.over.is_empty());
        assert!(!s_m1.over.is_empty());
        assert_eq!(p_m1.over[0].instance, "X1");
        assert_eq!(p_m1.over[0].local_shapes, s_m1.over[0].local_shapes);
        assert_eq!(p_m1.over[0].local_span, s_m1.over[0].local_span);
        assert!(
            p_m1.over[0].local_span.as_option().expect("span").at_den >= 1,
            "mesh-emitted orthogonal section must populate exact rational fields"
        );
    }
}

/// Compares two `LayerCurrent` slices field-by-field and by exact IEEE-754 bit
/// representation on every floating-point field (catching signed zeros as well
/// as 1-ULP drift).
fn assert_layers_bit_identical(actual: &[LayerCurrent], expected: &[LayerCurrent]) {
    let check_wire = |a: &WireCurrent, b: &WireCurrent| {
        assert_eq!(a, b);
        assert_eq!(a.value_ma.to_bits(), b.value_ma.to_bits());
        assert_eq!(a.limit_ma.to_bits(), b.limit_ma.to_bits());
        assert_eq!(a.ratio.to_bits(), b.ratio.to_bits());
        assert_eq!(a.width_um.to_bits(), b.width_um.to_bits());
        assert_eq!(a.x_um.to_bits(), b.x_um.to_bits());
        assert_eq!(a.y_um.to_bits(), b.y_um.to_bits());
        assert_eq!(
            a.judged_value_ma.map(f64::to_bits),
            b.judged_value_ma.map(f64::to_bits)
        );
        assert_eq!(
            a.judged_limit_ma.map(f64::to_bits),
            b.judged_limit_ma.map(f64::to_bits)
        );
        assert_eq!(
            a.judged_ratio.map(f64::to_bits),
            b.judged_ratio.map(f64::to_bits)
        );
    };
    assert_eq!(actual.len(), expected.len());
    for (la, lb) in actual.iter().zip(expected) {
        assert_eq!(la.layer, lb.layer);
        assert_eq!(
            la.worst.as_option().is_some(),
            lb.worst.as_option().is_some()
        );
        if let (Some(wa), Some(wb)) = (la.worst.as_option(), lb.worst.as_option()) {
            check_wire(wa, wb);
        }
        assert_eq!(la.over.len(), lb.over.len());
        for (oa, ob) in la.over.iter().zip(&lb.over) {
            check_wire(oa, ob);
        }
    }
}

/// Upper-bound switching-row pruning matches unpruned measurement bit-for-bit
/// across multi-layer sections and cuts, over-limit runs, forced response
/// tiling (`response_tile = Some(4)`), grouped regions (`RegionGroups`) with
/// per-period peak-tie fallback, non-monotonic grouped periods, component error
/// precedence, budget sizing, duplicate periods, and noise-floor fallback.
#[test]
fn pruned_switching_matches_unpruned_bit_for_bit() {
    let tech = Tech::new(gf180()).expect("gf180mcuD");

    let compare_pruned_vs_unpruned = |cell: &Cell,
                                      rules: &Rules,
                                      states: &[State<'_>],
                                      options: SolveOptions,
                                      groups: Option<&RegionGroups>|
     -> bool {
        let dc: Vec<usize> = (0..states.len()).filter(|&i| states[i].is_dc()).collect();
        let switching: Vec<usize> = (0..states.len()).filter(|&i| !states[i].is_dc()).collect();
        let amperes = states
            .iter()
            .map(|at| match at {
                State::Held(at) => at.amperes.iter().map(|(r, v)| (*r, v.as_slice())).collect(),
                State::Derived(_) => HashMap::new(),
            })
            .collect();
        let ats = Ats {
            states,
            amperes,
            dc: &dc,
            switching: &switching,
        };
        let mut reading_p = Reading {
            tech: &tech,
            temperature_c: 125.0,
            limits: HashMap::new(),
        };
        let mut reading_u = Reading {
            tech: &tech,
            temperature_c: 125.0,
            limits: HashMap::new(),
        };
        let mut probs_p = Vec::new();
        let mut probs_u = Vec::new();
        let mut checked = 0usize;
        let mut any_fallback = false;
        each_network_with_budgets(
            cell,
            rules,
            MeshSize::UNIT,
            3.0,
            None,
            LayerSections::CurrentDensity(1.0),
            None,
            NetworkBudgets::streaming(),
            |network| -> Result<(), Refused> {
                let res_p = measure_net_with_pruning(
                    &network,
                    &mut reading_p,
                    &ats,
                    &mut probs_p,
                    options,
                    groups,
                    true,
                )?;
                let res_u = measure_net_with_pruning(
                    &network,
                    &mut reading_u,
                    &ats,
                    &mut probs_u,
                    options,
                    groups,
                    false,
                )?;
                assert_eq!(res_p.is_some(), res_u.is_some());
                if let (Some((amp_p, worst_p, fell_back)), Some((amp_u, worst_u, _))) =
                    (res_p, res_u)
                {
                    any_fallback |= fell_back;
                    assert_eq!(amp_p.to_bits(), amp_u.to_bits());
                    let drawn = Drawn::of_with_transforms(&network, cell, &[], None);
                    let layers_p = layers(&network, &worst_p, &drawn, states)?;
                    let layers_u = layers(&network, &worst_u, &drawn, states)?;
                    assert_layers_bit_identical(&layers_p, &layers_u);
                    checked += 1;
                }
                Ok(())
            },
        )
        .expect("network walk");
        assert_eq!(probs_p, probs_u);
        assert!(checked > 0);
        any_fallback
    };

    // 1. Multi-layer net (m1 + via1 + m2 + contact) with multiple regions,
    //    over-limit metal, grouped regions, and repeated periods.
    let mut sketch = Sketch::default();
    let d0 = sketch.add("diff", rect(0, 0, 400, 400), "net_a");
    let d1 = sketch.add("diff", rect(0, 800, 400, 1200), "net_a");
    let d2 = sketch.add("diff", rect(2400, 0, 2800, 400), "net_a");
    sketch.add("nplus", rect(0, 0, 400, 400), "");
    sketch.add("nplus", rect(0, 800, 400, 1200), "");
    sketch.add("nplus", rect(2400, 0, 2800, 400), "");
    sketch.add("contact", rect(90, 90, 310, 310), "net_a");
    sketch.add("contact", rect(90, 890, 310, 1110), "net_a");
    sketch.add("contact", rect(2490, 90, 2710, 310), "net_a");
    sketch.add("m1", rect(0, 0, 3200, 400), "net_a");
    sketch.add("m1", rect(0, 400, 400, 1200), "net_a");
    sketch.add("via1", rect(2850, 90, 3110, 310), "net_a");
    sketch.add("m2", rect(2800, 0, 4400, 400), "net_a");
    sketch.pin("net_a", "m2", rect(4000, 0, 4400, 400));
    let cell = sketch.cell();
    let rules = rules_of(&tech, &cell);

    let times = vec![0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let p0 = entering(
        Some(times.clone()),
        &[
            (d0, vec![0.0, 0.5 * MA, 0.0, -0.25 * MA, 0.0]),
            (d1, vec![0.0, 0.5 * MA, 0.0, -0.25 * MA, 0.0]),
            (d2, vec![0.0, -0.2 * MA, 0.4 * MA, 0.0, 0.0]),
        ],
    );
    let p1 = entering(
        Some(times.clone()),
        &[
            (d0, vec![0.0, 6.0 * MA, 0.0, -3.0 * MA, 0.0]),
            (d1, vec![0.0, 6.0 * MA, 0.0, -3.0 * MA, 0.0]),
            (d2, vec![0.0, 0.0, 0.5 * MA, -0.5 * MA, 0.0]),
        ],
    );
    let p2 = p1.clone();
    let p3 = entering(
        Some(times.clone()),
        &[
            (d0, vec![0.0, 1e-6 * MA, 0.0, 0.0, 0.0]),
            (d1, vec![0.0, 1e-6 * MA, 0.0, 0.0, 0.0]),
            (d2, vec![0.0, 0.0, 1e-6 * MA, 0.0, 0.0]),
        ],
    );
    let states = [
        State::Held(&p0),
        State::Held(&p1),
        State::Held(&p2),
        State::Held(&p3),
    ];
    let groups = RegionGroups::from_groups([[d0, d1]]);

    for (opts, grp) in [
        (SolveOptions::default(), None),
        (
            SolveOptions {
                solve_chunk: Some(1),
                response_tile: Some(4),
            },
            None,
        ),
        (SolveOptions::default(), Some(&groups)),
        (
            SolveOptions {
                solve_chunk: Some(1),
                response_tile: Some(4),
            },
            Some(&groups),
        ),
    ] {
        assert!(!compare_pruned_vs_unpruned(
            &cell, &rules, &states, opts, grp
        ));
    }

    // 2. Per-period grouped peak certification parity (600 nm bottleneck):
    //    Period 0 carries a constant 0.00015 A across 3 grouped regions (where
    //    grouped coefficient 5000.0 yields 0.7499999999999999 vs 0.75 ungrouped)
    //    and period 1 carries a tiny dominated asymmetric peak-tie waveform.
    //    Per-period certification ensures pruned and unpruned produce identical
    //    bits regardless of whether the dominated period is pruned.
    let mut tie_sketch = Sketch::default();
    let mut tie_regs = Vec::new();
    for (x0, y0) in [(100, -700), (100, 100), (100, 900), (700, 100)] {
        tie_regs.push(tie_sketch.diffusion("a", rect(x0, y0, x0 + 400, y0 + 400)));
    }
    tie_sketch.add("m1", rect(0, -800, 1200, 1400), "a");
    tie_sketch.add("m1", rect(1200, 0, 4200, 600), "a");
    tie_sketch.pin("a", "m1", rect(3600, 0, 4200, 600));
    let tie_cell = tie_sketch.cell();
    let tie_rules = rules_of(&tech, &tie_cell);
    let tie_groups = RegionGroups::from_groups([[tie_regs[0], tie_regs[1], tie_regs[2]]]);
    let tie_times = vec![0.0, 5e-9, 6e-9, 8e-9, 10e-9];
    let const_wave = vec![0.00015; 5];
    let tie_p0 = entering(
        Some(tie_times.clone()),
        &[
            (tie_regs[0], const_wave.clone()),
            (tie_regs[1], const_wave.clone()),
            (tie_regs[2], const_wave),
            (tie_regs[3], vec![0.0; 5]),
        ],
    );
    let tiny_scale = 1e-3 * MA;
    let tie_p1 = entering(
        Some(tie_times.clone()),
        &[
            (tie_regs[0], vec![tiny_scale, tiny_scale, 0.0, 0.0, 0.0]),
            (tie_regs[1], vec![tiny_scale, tiny_scale, 0.0, 0.0, 0.0]),
            (tie_regs[2], vec![tiny_scale, tiny_scale, 0.0, 0.0, 0.0]),
            (
                tie_regs[3],
                vec![0.0, 0.0, -3.0 * tiny_scale, -3.0 * tiny_scale, 0.0],
            ),
        ],
    );
    let tie_states = [State::Held(&tie_p0), State::Held(&tie_p1)];
    compare_pruned_vs_unpruned(
        &tie_cell,
        &tie_rules,
        &tie_states,
        SolveOptions::default(),
        Some(&tie_groups),
    );

    // 3. Ill-formed (non-monotonic finite times) grouped period with an
    //    uncertain peak followed by a well-formed period must not tighten
    //    `PruneBounds` from the uncertified grouped figure.
    let nonmono_times = vec![0.0, 6e-9, 5e-9, 8e-9, 10e-9];
    let big_scale = 0.5 * MA;
    let nm_p0 = entering(
        Some(nonmono_times),
        &[
            (tie_regs[0], vec![big_scale, big_scale, 0.0, 0.0, 0.0]),
            (tie_regs[1], vec![big_scale, big_scale, 0.0, 0.0, 0.0]),
            (tie_regs[2], vec![big_scale, big_scale, 0.0, 0.0, 0.0]),
            (
                tie_regs[3],
                vec![0.0, 0.0, -3.0 * big_scale, -3.0 * big_scale, 0.0],
            ),
        ],
    );
    let nm_p1 = entering(
        Some(tie_times),
        &[
            (tie_regs[0], vec![0.2 * MA; 5]),
            (tie_regs[1], vec![0.2 * MA; 5]),
            (tie_regs[2], vec![0.2 * MA; 5]),
            (tie_regs[3], vec![0.0; 5]),
        ],
    );
    let nm_states = [State::Held(&nm_p0), State::Held(&nm_p1)];
    compare_pruned_vs_unpruned(
        &tie_cell,
        &tie_rules,
        &nm_states,
        SolveOptions::default(),
        Some(&tie_groups),
    );

    // 4. Noise-floor layer fallback: on period 0 `m2` is the loudest layer (so
    //    its dominated/dead-stub rows are pruned); on period 1 `m1` jumps to
    //    10 mA, pushing `m2` below `zero = NOISE * 10 mA`. `pruned_layers_verified`
    //    must trigger the unpruned fallback (`fell_back == true`) and match
    //    unpruned bit-for-bit.
    let mut noise_sketch = Sketch::default();
    let big_d = noise_sketch.add("diff", rect(0, 0, 400, 400), "noisy");
    noise_sketch.add("nplus", rect(0, 0, 400, 400), "");
    noise_sketch.add("contact", rect(90, 90, 310, 310), "noisy");
    noise_sketch.add("m1", rect(0, 0, 2000, 400), "noisy");
    noise_sketch.pin("noisy", "m1", rect(1600, 0, 2000, 400));
    let tiny_d = noise_sketch.add("diff", rect(0, 1200, 400, 1600), "noisy");
    noise_sketch.add("nplus", rect(0, 1200, 400, 1600), "");
    noise_sketch.add("contact", rect(90, 1290, 310, 1510), "noisy");
    noise_sketch.add("m1", rect(0, 1200, 800, 1600), "noisy");
    noise_sketch.add("via1", rect(490, 1290, 710, 1510), "noisy");
    noise_sketch.add("m2", rect(400, 1200, 2000, 1600), "noisy");
    // Dead m2 stub off the right end so `m2` always has zero-current rows to prune.
    noise_sketch.add("m2", rect(2000, 1200, 3200, 1600), "noisy");
    noise_sketch.add("via1", rect(1690, 1290, 1910, 1510), "noisy");
    noise_sketch.add("m1", rect(1600, 400, 2000, 1600), "noisy");
    let noise_cell = noise_sketch.cell();
    let noise_rules = rules_of(&tech, &noise_cell);
    let np0 = entering(
        Some(times.clone()),
        &[
            (big_d, vec![0.0, 1e-9 * MA, 0.0, 0.0, 0.0]),
            (tiny_d, vec![0.0, 1e-8 * MA, 0.0, 0.0, 0.0]),
        ],
    );
    let np1 = entering(
        Some(times.clone()),
        &[
            (big_d, vec![0.0, 10.0 * MA, 0.0, -5.0 * MA, 0.0]),
            (tiny_d, vec![0.0, 1e-8 * MA, 0.0, 0.0, 0.0]),
        ],
    );
    let noise_states = [State::Held(&np0), State::Held(&np1)];
    assert!(
        compare_pruned_vs_unpruned(
            &noise_cell,
            &noise_rules,
            &noise_states,
            SolveOptions::default(),
            None,
        ),
        "noise-floor layer must trigger end-of-net unpruned fallback"
    );

    // 5. Component streaming error precedence: Component 0 (pinned) failing in
    //    derived switching waveform read must take precedence over Component 1
    //    (unpinned) failing in `no_pin`.
    let mut comp_sketch = Sketch::default();
    let c0_d = comp_sketch.diffusion("split", rect(0, 0, 400, 400));
    comp_sketch.add("m1", rect(0, 0, 1200, 400), "split");
    comp_sketch.pin("split", "m1", rect(800, 0, 1200, 400));
    let c1_d = comp_sketch.diffusion("split", rect(0, 2000, 400, 2400));
    comp_sketch.add("m1", rect(0, 2000, 1200, 2400), "split");
    let comp_cell = comp_sketch.cell();
    let comp_rules = rules_of(&tech, &comp_cell);

    struct CompOrderDerive {
        c0: i64,
        c1: i64,
        entered_regs: Vec<i64>,
        times: Vec<f64>,
    }
    impl Derive for CompOrderDerive {
        fn state(&self) -> &str {
            "sw"
        }
        fn condition(&self) -> &str {
            "tt"
        }
        fn key(&self) -> usize {
            7
        }
        fn points(&self) -> usize {
            self.times.len()
        }
        fn times(&self) -> Result<Vec<f64>, Raised> {
            Ok(self.times.clone())
        }
        fn entered(&self) -> &[i64] {
            &self.entered_regs
        }
        fn regions(&self, regions: &[i64]) -> Result<Derived, Raised> {
            if regions == [self.c0] {
                return Err(Raised::Value("comp0_switching_error".to_string()));
            }
            let amps = regions
                .iter()
                .map(|&r| {
                    if r == self.c0 || r == self.c1 {
                        Some(vec![0.0, 1.0 * MA, 0.0, 0.0, 0.0])
                    } else {
                        None
                    }
                })
                .collect();
            let gross = regions
                .iter()
                .map(|&r| {
                    if r == self.c0 || r == self.c1 {
                        Some(vec![0.0, 1.0 * MA, 0.0, 0.0, 0.0])
                    } else {
                        None
                    }
                })
                .collect();
            let left_out = regions
                .iter()
                .map(|&r| {
                    if r == self.c1 {
                        Some(vec![0.0; 2])
                    } else {
                        None
                    }
                })
                .collect();
            Ok(Derived {
                amperes: amps,
                gross,
                left_out,
            })
        }
    }
    let comp_derive = CompOrderDerive {
        c0: c0_d,
        c1: c1_d,
        entered_regs: vec![c0_d, c1_d],
        times,
    };
    let comp_err = measure_states(
        &comp_cell,
        &[],
        &comp_rules,
        &tech,
        125.0,
        &[State::Derived(&comp_derive)],
        MeshSize::UNIT,
        3.0,
    )
    .expect_err("Component 0 switching error must precede Component 1 no_pin error");
    assert!(
        matches!(comp_err, Refused::Raised(Raised::Value(ref m)) if m == "comp0_switching_error"),
        "expected comp0_switching_error, got {comp_err:?}"
    );

    // 6. Capacity-based response tile budget checks: verify actual allocated
    //    CSR capacities and mixed-certification `buffered` capacities stay
    //    strictly within `RESPONSE_BUDGET_BYTES` for both dense high-region
    //    tiles and many-period grouped tiles (e.g. 2 grouped cols, 34 periods,
    //    1 uncertain + 33 certified).
    for (rows, regs, n_act, grouped) in [
        (900_000usize, 2usize, 4usize, true),
        (900_000, 2, 4, false),
        (200_000, 2, 34, true),
        (100_000, 200, 1, true),
        (100_000, 200, 4, false),
    ] {
        let extra = switching_tile_extra_bytes(regs, grouped);
        let tile =
            response_tile_rows_with_budget(rows, regs, n_act, extra, RESPONSE_BUDGET_BYTES, None);
        let actual_per_row = regs * 8 + extra + n_act * 36;
        assert!(
            tile * actual_per_row <= RESPONSE_BUDGET_BYTES,
            "tile={tile} * actual_per_row={actual_per_row} exceeds RESPONSE_BUDGET_BYTES for ({rows}, {regs}, {n_act}, grouped={grouped})"
        );
    }
    // Concrete capacity check for the dense 200-region, 4-period ungrouped tile:
    // response buffer + actual `PreparedResponse` CSR capacity + 4 periods.
    {
        let regs = 200usize;
        let n_act = 4usize;
        let extra = switching_tile_extra_bytes(regs, false);
        let tile = response_tile_rows_with_budget(
            100_000,
            regs,
            n_act,
            extra,
            RESPONSE_BUDGET_BYTES,
            None,
        );
        // Use 200 unique rows (40,000 nonzeros, just above 32,768 so unchecked
        // `Vec` doubling would jump to 65,536 and breach the 256 MiB budget).
        let sample_rows = 200usize;
        let sample_vals: Vec<f64> = (0..sample_rows * regs)
            .map(|k| (k as f64 + 1.0) * 1e-4)
            .collect();
        let prep = PreparedResponse::new(matrix(&sample_vals, sample_rows, regs));
        let csr_per_row = prep.allocated_bytes().div_ceil(sample_rows);
        let scaled_total = tile * (regs * 8 + csr_per_row + n_act * 36);
        assert!(
            scaled_total <= RESPONSE_BUDGET_BYTES,
            "dense 200-region tile={tile} scaled_total={scaled_total} exceeds RESPONSE_BUDGET_BYTES (csr_per_row={csr_per_row})"
        );
    }
    // Concrete capacity check for mixed-certification grouped fallback (2 cols,
    // 34 periods, 1 uncertain period + 33 certified periods): `buffered` is
    // reused directly without a secondary per-row `Vec<Vec<...>>` expansion.
    {
        let regs = 2usize;
        let n_act = 34usize;
        let extra = switching_tile_extra_bytes(regs, true);
        let tile = response_tile_rows_with_budget(
            200_000,
            regs,
            n_act,
            extra,
            RESPONSE_BUDGET_BYTES,
            None,
        );
        let sample_rows = 1_024usize;
        let mut buffered: Vec<CachedPrunedPeriod> = Vec::with_capacity(n_act);
        for p in 0..n_act {
            let mut rows_vec: Vec<u32> = (0..sample_rows as u32).collect();
            let mut vals_vec: Vec<[f64; FIGURES]> = vec![[1.0; FIGURES]; sample_rows];
            rows_vec.shrink_to_fit();
            vals_vec.shrink_to_fit();
            let mut unc = if p == 0 {
                (0..sample_rows).collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            unc.shrink_to_fit();
            buffered.push(Rc::new((
                PrunedPeriod::Sparse {
                    rows: rows_vec,
                    values: vals_vec,
                },
                unc,
            )));
        }
        let live_per_row = buffered_pruned_live_bytes(&buffered).div_ceil(sample_rows);
        assert!(
            tile * live_per_row <= RESPONSE_BUDGET_BYTES,
            "grouped 34-period buffered live bytes ({} for tile={tile}) must stay strictly inside RESPONSE_BUDGET_BYTES",
            tile * live_per_row
        );
    }
    // Concrete capacity check for unpruned grouped `figures_over` (2 cols,
    // 34 distinct held periods, every row uncertified): deduplication indexes
    // directly into `found`/`uncertain_by_period` with exact-capacity vectors,
    // keeping peak memory strictly inside `RESPONSE_BUDGET_BYTES`.
    {
        let regs = 2usize;
        let n_act = 34usize;
        let extra = switching_tile_extra_bytes(regs, true);
        let tile = response_tile_rows_with_budget(
            200_000,
            regs,
            n_act,
            extra,
            RESPONSE_BUDGET_BYTES,
            None,
        );
        let sample_rows = 512usize;
        let sample_resp: Vec<f64> = (0..sample_rows * regs)
            .map(|k| ((k % 97) as f64 + 1.0) * 1e-3)
            .collect();
        let prep = PreparedResponse::new(matrix(&sample_resp, sample_rows, regs));
        let mut enterings: Vec<Entering> = Vec::with_capacity(n_act);
        let mut active_meta: Vec<Switching> = Vec::with_capacity(n_act);
        for p in 0..n_act {
            // Equal opposite peaks with unequal directional averages (`up != down`)
            // trigger peak-tie uncertainty on every row while distinct `t1` keeps
            // all 34 periods non-deduplicated.
            let t1 = 1e-9 + (p as f64) * 1e-12;
            enterings.push(Entering {
                state: format!("p{p}"),
                condition: String::new(),
                times: Some(vec![0.0, t1, 1.1 * t1, 2.0 * t1]),
                amperes: vec![
                    (0i64, vec![1e-3, 1e-3, -1e-3, 1e-3]),
                    (1i64, vec![0.0, 0.0, 0.0, 0.0]),
                ],
                gross: HashMap::new(),
                left_out: HashMap::new(),
            });
            active_meta.push(Switching {
                i: p,
                points: 4,
                carried: Ok((1e-3, 1e-3)),
                switched: vec![true, true],
            });
        }
        let states: Vec<State<'_>> = enterings.iter().map(State::Held).collect();
        let active_refs: Vec<&Switching> = active_meta.iter().collect();
        let switching_ids: Vec<usize> = (0..n_act).collect();
        let ats_amps: Vec<HashMap<i64, &[f64]>> = enterings
            .iter()
            .map(|e| e.amperes.iter().map(|(r, v)| (*r, v.as_slice())).collect())
            .collect();
        let ats = Ats {
            states: &states,
            amperes: ats_amps,
            dc: &[],
            switching: &switching_ids,
        };
        let peak_certs = vec![
            Some(PeakCert {
                row_scale: 1e-2,
                bi_limit: 1e-4,
            });
            sample_rows
        ];
        let mut uncertain_by_period: Vec<Vec<usize>> = (0..n_act).map(|_| Vec::new()).collect();
        let found = figures_over(
            &sample_resp,
            &active_refs,
            &[0, 1],
            &ats,
            None,
            Some((&peak_certs, &mut uncertain_by_period)),
        )
        .expect("unpruned grouped figures_over succeeds");
        assert!(
            uncertain_by_period.iter().all(|u| u.len() == sample_rows),
            "every row in every period should be marked uncertified"
        );
        let found_bytes: usize = found
            .iter()
            .map(Vec::capacity)
            .sum::<usize>()
            .saturating_mul(std::mem::size_of::<f64>());
        let unc_bytes: usize = uncertain_by_period
            .iter()
            .map(Vec::capacity)
            .sum::<usize>()
            .saturating_mul(std::mem::size_of::<usize>());
        let peak_sample_bytes = sample_resp
            .capacity()
            .saturating_mul(std::mem::size_of::<f64>())
            .saturating_add(prep.allocated_bytes())
            .saturating_add(found_bytes)
            .saturating_add(unc_bytes)
            .saturating_add(sample_rows.saturating_mul(
                std::mem::size_of::<Option<PeakCert>>()
                    + 2 * std::mem::size_of::<bool>()
                    + std::mem::size_of::<usize>(),
            ));
        let peak_per_row = peak_sample_bytes.div_ceil(sample_rows);
        assert!(
            tile * peak_per_row <= RESPONSE_BUDGET_BYTES,
            "unpruned grouped 34-period peak ({} for tile={tile}, peak_per_row={peak_per_row}) must stay strictly inside RESPONSE_BUDGET_BYTES",
            tile * peak_per_row
        );
    }
}

#[test]
fn single_node_exit_superposition_matches_direct_across_cases() {
    let tech = Tech::new(gf180()).expect("gf180mcuD tech");

    let assert_layers_close = |a: &[LayerCurrent], b: &[LayerCurrent], max_rel: f64| {
        assert_eq!(a.len(), b.len(), "layer count mismatch");
        for (la, lb) in a.iter().zip(b) {
            assert_eq!(la.layer, lb.layer);
            assert_eq!(
                la.worst.as_option().is_some(),
                lb.worst.as_option().is_some()
            );
            assert_eq!(la.over.len(), lb.over.len());
            let mut pairs: Vec<(&WireCurrent, &WireCurrent)> = Vec::new();
            if let (Some(wa), Some(wb)) = (la.worst.as_option(), lb.worst.as_option()) {
                pairs.push((wa, wb));
            }
            for (wa, wb) in la.over.iter().zip(&lb.over) {
                pairs.push((wa, wb));
            }
            for (wa, wb) in pairs {
                assert_eq!(wa.state, wb.state);
                assert_eq!(wa.condition, wb.condition);
                assert_eq!(wa.resistances, wb.resistances);
                assert_eq!(wa.exit, wb.exit);
                assert_eq!(wa.figure, wb.figure);
                assert_eq!(wa.judged_figure, wb.judged_figure);
                assert_eq!(wa.cuts, wb.cuts);
                assert_eq!(wa.width_um.to_bits(), wb.width_um.to_bits());
                assert_eq!(wa.x_um.to_bits(), wb.x_um.to_bits());
                assert_eq!(wa.y_um.to_bits(), wb.y_um.to_bits());
                assert_eq!(wa.limit_ma.to_bits(), wb.limit_ma.to_bits());
                for (va, vb) in [(wa.value_ma, wb.value_ma), (wa.ratio, wb.ratio)] {
                    let rel = (va - vb).abs() / va.abs().max(vb.abs()).max(1e-30);
                    assert!(
                        rel <= max_rel,
                        "layer {} value mismatch: {va:.17e} vs {vb:.17e} (rel={rel:.3e} > {max_rel:.3e})",
                        la.layer
                    );
                }
            }
        }
    };

    let compare_super_vs_direct = |cell: &Cell,
                                   rules: &Rules,
                                   states: &[State<'_>],
                                   options: SolveOptions,
                                   groups: Option<&RegionGroups>,
                                   max_rel: f64| {
        let dc: Vec<usize> = (0..states.len()).filter(|&i| states[i].is_dc()).collect();
        let switching: Vec<usize> = (0..states.len()).filter(|&i| !states[i].is_dc()).collect();
        let amperes: Vec<HashMap<i64, &[f64]>> = states
            .iter()
            .map(|state| match state {
                State::Held(e) => e.amperes.iter().map(|(r, v)| (*r, v.as_slice())).collect(),
                State::Derived(_) => HashMap::new(),
            })
            .collect();
        let ats = Ats {
            states,
            amperes,
            dc: &dc,
            switching: &switching,
        };
        let mut reading_s = Reading {
            tech: &tech,
            temperature_c: 125.0,
            limits: HashMap::new(),
        };
        let mut reading_d = Reading {
            tech: &tech,
            temperature_c: 125.0,
            limits: HashMap::new(),
        };
        let mut probs_s = Vec::new();
        let mut probs_d = Vec::new();
        let mut checked = 0usize;
        each_network_with_budgets(
            cell,
            rules,
            MeshSize::UNIT,
            3.0,
            None,
            LayerSections::CurrentDensity(1.0),
            None,
            NetworkBudgets::streaming(),
            |network| -> Result<(), Refused> {
                SUPER_TILE_STATS.with(|s| s.set((0, 0)));
                let res_s = measure_net_with_pruning(
                    &network,
                    &mut reading_s,
                    &ats,
                    &mut probs_s,
                    options,
                    groups,
                    true,
                )?;
                let (super_ok, super_fb) = SUPER_TILE_STATS.with(std::cell::Cell::get);
                let res_d = measure_net_with_pruning(
                    &network,
                    &mut reading_d,
                    &ats,
                    &mut probs_d,
                    options,
                    groups,
                    false,
                )?;
                assert_eq!(res_s.is_some(), res_d.is_some());
                if let (Some((amp_s, worst_s, retried_s)), Some((amp_d, worst_d, _))) =
                    (res_s, res_d)
                {
                    assert!(!retried_s, "superposition net unexpectedly retried unpruned");
                    assert!(
                        super_ok > 0 && super_fb == 0,
                        "expected superposition tiles to complete without fallback (ok={super_ok}, fb={super_fb})"
                    );
                    assert_eq!(amp_s.to_bits(), amp_d.to_bits());
                    let drawn = Drawn::of_with_transforms(&network, cell, &[], None);
                    let layers_s = layers(&network, &worst_s, &drawn, states)?;
                    let layers_d = layers(&network, &worst_d, &drawn, states)?;
                    assert_layers_close(&layers_s, &layers_d, max_rel);
                    checked += 1;
                }
                Ok(())
            },
        )
        .expect("network walk");
        assert_eq!(probs_s, probs_d);
        assert!(checked > 0);
    };

    // 1. Multi-pin power trunk (3 pins -> 1 joined multi-node exit + 9 single-node
    //    exits) with BOTH DC and switching states, multi-region grouping,
    //    repeated periods, and forced small tiling/chunking.
    let mut sketch = Sketch::default();
    let d0 = sketch.add("diff", rect(0, 0, 400, 400), "vdd");
    let d1 = sketch.add("diff", rect(0, 800, 400, 1200), "vdd");
    let d2 = sketch.add("diff", rect(2400, 0, 2800, 400), "vdd");
    let d3 = sketch.add("diff", rect(4800, 0, 5200, 400), "vdd");
    for r in [
        rect(0, 0, 400, 400),
        rect(0, 800, 400, 1200),
        rect(2400, 0, 2800, 400),
        rect(4800, 0, 5200, 400),
    ] {
        sketch.add("nplus", r, "");
    }
    sketch.add("contact", rect(90, 90, 310, 310), "vdd");
    sketch.add("contact", rect(90, 890, 310, 1110), "vdd");
    sketch.add("contact", rect(2490, 90, 2710, 310), "vdd");
    sketch.add("contact", rect(4890, 90, 5110, 310), "vdd");
    sketch.add("m1", rect(0, 0, 5600, 400), "vdd");
    sketch.add("m1", rect(0, 400, 400, 1200), "vdd");
    sketch.add("via1", rect(100, 90, 360, 310), "vdd");
    sketch.add("via1", rect(2500, 90, 2760, 310), "vdd");
    sketch.add("via1", rect(4900, 90, 5160, 310), "vdd");
    sketch.add("m2", rect(0, 0, 5600, 400), "vdd");
    sketch.pin("vdd", "m2", rect(0, 0, 600, 400));
    sketch.pin("vdd", "m2", rect(2400, 0, 3000, 400));
    sketch.pin("vdd", "m2", rect(4800, 0, 5400, 400));
    let cell = sketch.cell();
    let rules = rules_of(&tech, &cell);
    let groups = RegionGroups::from_groups([[d0, d1]]);

    let dc0 = entering(
        None,
        &[
            (d0, vec![0.4 * MA]),
            (d1, vec![0.4 * MA]),
            (d2, vec![0.2 * MA]),
            (d3, vec![0.3 * MA]),
        ],
    );
    let dc1 = entering(
        None,
        &[
            (d0, vec![0.8 * MA]),
            (d1, vec![0.8 * MA]),
            (d2, vec![-0.1 * MA]),
            (d3, vec![0.5 * MA]),
        ],
    );
    let times = vec![0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let sw0 = entering(
        Some(times.clone()),
        &[
            (d0, vec![0.0, 0.6 * MA, 0.0, -0.3 * MA, 0.0]),
            (d1, vec![0.0, 0.6 * MA, 0.0, -0.3 * MA, 0.0]),
            (d2, vec![0.0, 0.2 * MA, 0.5 * MA, -0.1 * MA, 0.0]),
            (d3, vec![0.0, 0.3 * MA, -0.2 * MA, 0.4 * MA, 0.0]),
        ],
    );
    let sw1 = entering(
        Some(times.clone()),
        &[
            (d0, vec![0.0, 4.0 * MA, 0.0, -2.0 * MA, 0.0]),
            (d1, vec![0.0, 4.0 * MA, 0.0, -2.0 * MA, 0.0]),
            (d2, vec![0.0, 0.5 * MA, 1.0 * MA, -0.5 * MA, 0.0]),
            (d3, vec![0.0, 1.0 * MA, 0.0, -0.5 * MA, 0.0]),
        ],
    );
    let sw2 = sw1.clone();
    // Asymmetric equal-peak tie period to exercise per-exit peak certification.
    let tie_times = vec![0.0, 2e-9, 2.2e-9, 4e-9];
    let sw_tie = entering(
        Some(tie_times),
        &[
            (d0, vec![MA, MA, -MA, MA]),
            (d1, vec![MA, MA, -MA, MA]),
            (d2, vec![0.0, 0.0, 0.0, 0.0]),
            (d3, vec![0.0, 0.0, 0.0, 0.0]),
        ],
    );
    let mixed_states = [
        State::Held(&dc0),
        State::Held(&dc1),
        State::Held(&sw0),
        State::Held(&sw1),
        State::Held(&sw2),
        State::Held(&sw_tie),
    ];
    for (opts, grp) in [
        (SolveOptions::default(), None),
        (
            SolveOptions {
                solve_chunk: Some(1),
                response_tile: Some(4),
            },
            None,
        ),
        (SolveOptions::default(), Some(&groups)),
        (
            SolveOptions {
                solve_chunk: Some(1),
                response_tile: Some(4),
            },
            Some(&groups),
        ),
    ] {
        compare_super_vs_direct(&cell, &rules, &mixed_states, opts, grp, 1e-8);
    }

    // 2. DC-only multi-pin net (exercises DC-only superposition + DC pruning +
    //    `record_row_uniform_limit` + `pruned_layers_verified`).
    let dc_only = [State::Held(&dc0), State::Held(&dc1)];
    compare_super_vs_direct(
        &cell,
        &rules,
        &dc_only,
        SolveOptions {
            solve_chunk: Some(1),
            response_tile: Some(4),
        },
        None,
        1e-8,
    );

    // 3. Symmetric 2-pin net: verifies chronological tie-breaking (exit 0 wins
    //    over symmetric exit 1) in both DC and switching.
    let mut sym = Sketch::default();
    let sd = sym.add("diff", rect(1000, 0, 1400, 400), "sym");
    sym.add("nplus", rect(1000, 0, 1400, 400), "");
    sym.add("contact", rect(1090, 90, 1310, 310), "sym");
    sym.add("m1", rect(0, 0, 2400, 400), "sym");
    sym.pin("sym", "m1", rect(0, 0, 400, 400));
    sym.pin("sym", "m1", rect(2000, 0, 2400, 400));
    let sym_cell = sym.cell();
    let sym_rules = rules_of(&tech, &sym_cell);
    let sym_dc = entering(None, &[(sd, vec![0.5 * MA])]);
    let sym_sw = entering(
        Some(vec![0.0, 1e-9, 2e-9]),
        &[(sd, vec![0.0, 0.5 * MA, 0.0])],
    );
    compare_super_vs_direct(
        &sym_cell,
        &sym_rules,
        &[State::Held(&sym_dc), State::Held(&sym_sw)],
        SolveOptions::default(),
        None,
        1e-8,
    );

    // 4. Non-finite DC entry on `g_0` must NOT be masked when exit 0 grounds
    //    `g_0`: superposition declines and falls back to direct per-exit solves
    //    so exit 1 reports the exact `NotFinite` RHS error.
    let bad_dc = entering(
        None,
        &[
            (d0, vec![f64::NAN]),
            (d1, vec![0.1 * MA]),
            (d2, vec![0.1 * MA]),
            (d3, vec![0.1 * MA]),
        ],
    );
    let bad_err = measure_states(
        &cell,
        &[],
        &rules,
        &tech,
        125.0,
        &[State::Held(&dc0), State::Held(&bad_dc)],
        MeshSize::UNIT,
        3.0,
    )
    .expect_err("non-finite DC entry must still fail");
    assert!(
        matches!(bad_err, Refused::Solve(solve::Error::NotFinite(_))),
        "expected Solve::NotFinite, got {bad_err:?}"
    );

    // 5. `super_tile_height` memory budget checks across wide exit/region/DC
    //    counts verify peak live bytes stay strictly inside `RESPONSE_BUDGET_BYTES`
    //    (including DC-only runs with 511 targets and dense DC uncertainty).
    for (rows, num_targets, regs, dc_kept, has_sw) in [
        (100_000usize, 110usize, 200usize, 20usize, true),
        (100_000, 511, 200, 75, true),
        (200_000, 511, 2, 200, true),
        (200_000, 511, 0, 200, false),
        (200_000, 511, 0, 1, false),
    ] {
        let tile = super_tile_height(rows, num_targets, regs, dc_kept, has_sw, None);
        let u_bytes = num_targets * 8 + 16;
        let sw_bytes = if has_sw {
            regs * 8 + PreparedResponse::extra_bytes_per_row(regs) + 288
        } else {
            0
        };
        let dc_bytes = dc_kept * 8 + if dc_kept > 0 { 64 } else { 0 };
        let rec_reserve = if has_sw || dc_kept > 0 {
            SUPER_RECORDS_BUDGET_BYTES
        } else {
            0
        };
        let peak = tile * (u_bytes + sw_bytes.max(dc_bytes)) + rec_reserve;
        assert!(
            peak <= RESPONSE_BUDGET_BYTES,
            "super_tile_height={tile} peak={peak} exceeds RESPONSE_BUDGET_BYTES for ({rows}, D={num_targets}, K={regs}, dc={dc_kept}, sw={has_sw})"
        );
    }
    // Worst-case live capacities for records, uncertainty buffers, refinement
    // index/period vectors (without `BTreeMap`), and single-row compaction
    // scratch fit strictly inside `SUPER_RECORDS_BUDGET_BYTES`, and a dense
    // 4,000 × 4,000 switching refinement sub-tile with live `PreparedResponse`
    // and simultaneous `compact_super_records` stays inside `RESPONSE_BUDGET_BYTES`.
    let sw_rec_cap = SUPER_MAX_RECORDS.next_power_of_two() * std::mem::size_of::<SuperRecord>();
    let dc_unc_cap = SUPER_MAX_DC_UNCERTAIN.next_power_of_two() * 2 * std::mem::size_of::<usize>()
        + MAX_SUPERPOSITION_EXITS * std::mem::size_of::<Vec<usize>>();
    assert!(
        sw_rec_cap + dc_unc_cap <= SUPER_RECORDS_BUDGET_BYTES,
        "sw_rec_cap={sw_rec_cap} + dc_unc_cap={dc_unc_cap} exceeds SUPER_RECORDS_BUDGET_BYTES"
    );
    let sw_unc_cap =
        SUPER_MAX_UNCERTAIN.next_power_of_two() * 2 * std::mem::size_of::<(u32, u32)>()
            + MAX_SUPERPOSITION_EXITS * std::mem::size_of::<Vec<(u32, u32)>>();
    let pending_cap =
        2 * SUPER_MAX_UNCERTAIN.next_power_of_two() * (std::mem::size_of::<u32>() + 1);
    let refine_aux_cap = 2 * SUPER_MAX_UNCERTAIN * std::mem::size_of::<u32>();
    let refine_regs = 4_000usize;
    let refine_rows = 4_000usize;
    let refine_extra = switching_tile_extra_bytes(refine_regs, false);
    let refine_reserve = SUPER_RECORDS_BUDGET_BYTES + refine_rows * FIGURES * 8;
    let refine_budget = RESPONSE_BUDGET_BYTES.saturating_sub(refine_reserve);
    let refine_sub = response_tile_rows_with_budget(
        refine_rows,
        refine_regs,
        1,
        refine_extra,
        refine_budget,
        None,
    );
    // Exercise actual `PreparedResponse` + `compact_super_records` capacity on a
    // scaled dense sub-tile and measure actual compaction scratch capacity.
    let sample_sub = 256usize;
    let sample_resp: Vec<f64> = (0..sample_sub * refine_regs)
        .map(|k| (k as f64 + 1.0) * 1e-4)
        .collect();
    let sample_prep = PreparedResponse::new(matrix(&sample_resp, sample_sub, refine_regs));
    let actual_sub_per_row =
        (sample_resp.capacity() * 8 + sample_prep.allocated_bytes() + sample_sub * 32)
            .div_ceil(sample_sub);
    let sample_comp_n = 1_024usize;
    let mut comp_recs: Vec<SuperRecord> = (0..sample_comp_n as u32)
        .map(|p| SuperRecord {
            row: 0,
            period: p,
            exit: 0,
            figs: [1.0 + (p as f64) * 1e-3, 0.0, 0.0, 0.0],
        })
        .collect();
    let comp_row_layer = [0u32];
    let comp_row_limits = [1.0, f64::NAN, f64::NAN, f64::NAN];
    let comp_spec = PruneTileSpec {
        global_row_start: 0,
        n_sec_in_tile: 1,
        row_layer: &comp_row_layer,
        row_limits: &comp_row_limits,
        row_scales: None,
    };
    let mut comp_bounds = PruneBounds::with_rows(1, 1);
    compact_super_records(&mut comp_recs, &comp_spec, &mut comp_bounds, None);
    assert!(comp_recs.len() < 16, "clean-gap records should compact");
    let measured_compact_per_rec = last_compact_scratch_bytes().div_ceil(sample_comp_n);
    let compact_scratch_cap = SUPER_MAX_RECORDS * measured_compact_per_rec;
    assert!(
        sw_rec_cap + sw_unc_cap + pending_cap + refine_aux_cap + compact_scratch_cap
            <= SUPER_RECORDS_BUDGET_BYTES,
        "simultaneous Phase-1b records/unc/refine/compaction reserve ({} with {} B/rec scratch) exceeds SUPER_RECORDS_BUDGET_BYTES",
        sw_rec_cap + sw_unc_cap + pending_cap + refine_aux_cap + compact_scratch_cap,
        measured_compact_per_rec
    );
    let refine_peak = refine_sub * actual_sub_per_row + refine_reserve;
    assert!(
        refine_peak <= RESPONSE_BUDGET_BYTES,
        "refinement peak={refine_peak} exceeds RESPONSE_BUDGET_BYTES (sub={refine_sub}, per_row={actual_sub_per_row})"
    );
    // Direct DC fallback sub-tile sizing must reserve recording scratch
    // (`4 * n_cols * 8`) before sizing `dc_vals` (e.g. 4,096 cols × 8,192 rows).
    {
        let n_cols = 4_096usize;
        let kept_len = 4_096usize;
        let tile_rows = 8_192usize;
        let per_row = kept_len * std::mem::size_of::<f64>();
        let scratch = n_cols * 4 * std::mem::size_of::<f64>();
        let sub_height = direct_dc_fallback_sub_height(tile_rows, kept_len, n_cols);
        assert!(
            sub_height * per_row + scratch <= RESPONSE_BUDGET_BYTES,
            "direct DC fallback sub_height={sub_height} exceeds RESPONSE_BUDGET_BYTES"
        );
        assert!(
            sub_height < tile_rows,
            "4,096 cols × 8,192 rows must split to keep dc_vals + recording scratch inside 256 MiB"
        );
    }

    // 7. Huge injection on a weak edge (`g = 1e-100`, `I = 1e250` on `g_0`):
    //    `L_0` drops `g_0`'s RHS while direct grounding of the other node
    //    overflows potential (`1e350`) to `NotFinite`. `can_superpose_exit_run`
    //    must reject the component via the RHS-potential bound.
    {
        let ov_net = Network {
            net: "ov".to_string(),
            nodes: 2,
            a: vec![0],
            b: vec![1],
            layers: vec!["m1".to_string()],
            face_layer: vec![0],
            face_factor: vec![1.0],
            sections: vec![Section::new(
                "m1",
                Span::Axis {
                    axis: Axis::X,
                    at: 50.0,
                    low: 0,
                    high: 100,
                },
            )],
            rows: vec![0],
            columns: vec![0],
            ..Default::default()
        };
        let ov_comp = [0usize, 1];
        let ov_member = vec![true, true];
        let ov_conds = [1e-100];
        let ov_feeds = Feeds {
            nodes: vec![0],
            regions: vec![],
            node_shares: vec![vec![]],
            region_shares: vec![],
        };
        let ov_comp_feeds = ComponentFeeds {
            member: ov_member,
            ons: vec![0],
            dc_here: vec![0],
            here: vec![],
            active: vec![],
            share: HashMap::new(),
        };
        let ov_into = vec![vec![1e250]];
        let ov_exits = [
            Exit {
                name: "e0".to_string(),
                nodes: vec![0],
            },
            Exit {
                name: "e1".to_string(),
                nodes: vec![1],
            },
        ];
        assert!(
            can_superpose_exit_run(
                &ov_net,
                &ov_feeds,
                &ov_comp_feeds,
                &ov_conds,
                &ov_into,
                None,
                true,
                ov_comp.len(),
                &ov_exits,
            )
            .is_none(),
            "huge DC injection on 1e-100 S edge must disqualify superposition so potential overflow is preserved"
        );
    }

    // 8. End-to-end 3-node path (`g = 1.0` and `g_weak = 2^-26`) with switching
    //    shares `(p, 1 - p)` (`p = 1027 / 2^28`, `limit = p * 1.0005`): strong
    //    edge shift is `0.0`, while direct grounding of the weak-edge endpoint
    //    suffers `V_0 - V_1` potential-subtraction cancellation (`~3.8296e-6 >
    //    limit`). `measure_single_node_exit_run` must detect this via
    //    `row_pot_factor` and match direct `Solved::of` bit-for-bit.
    {
        let p = 1027.0 / ((1u64 << 28) as f64);
        let lim = p * 1.0005;
        let g_weak = 1.0 / ((1u64 << 26) as f64);
        let pot_net = Network {
            net: "pot_cancel".to_string(),
            nodes: 3,
            a: vec![0, 1],
            b: vec![1, 2],
            layers: vec!["m1".to_string()],
            face_layer: vec![0, 0],
            face_factor: vec![1.0, 1.0],
            sections: vec![Section::new(
                "m1",
                Span::Axis {
                    axis: Axis::X,
                    at: 50.0,
                    low: 0,
                    high: 100,
                },
            )],
            rows: vec![0],
            columns: vec![0],
            ..Default::default()
        };
        let pot_comp = [0usize, 1, 2];
        let pot_conds = [1.0, g_weak];
        let pot_feeds = Feeds {
            nodes: vec![0, 1],
            regions: vec![10],
            node_shares: vec![vec![(0, p)], vec![(0, 1.0 - p)]],
            region_shares: vec![vec![(0, p), (1, 1.0 - p)]],
        };
        let mut pot_share = HashMap::new();
        pot_share.insert(0usize, 1.0);
        let pot_wave = Switching {
            i: 0,
            points: 2,
            carried: Ok((1.0, 1.0)),
            switched: vec![true],
        };
        let pot_comp_feeds = ComponentFeeds {
            member: vec![true, true, true],
            ons: vec![0, 1],
            dc_here: vec![],
            here: vec![0],
            active: vec![&pot_wave],
            share: pot_share,
        };
        let pot_exits = [
            Exit {
                name: "e_mid".to_string(),
                nodes: vec![1],
            },
            Exit {
                name: "e_weak".to_string(),
                nodes: vec![2],
            },
        ];
        let pot_net_limits = Net {
            units: Units {
                per_section: vec![1.0],
                per_cut: vec![],
            },
            dc_section_limits: vec![lim],
            dc_cut_limits: vec![],
            section_limits: vec![lim, f64::NAN, f64::NAN, f64::NAN],
            cut_limits: vec![],
        };
        let sw_state = entering(Some(vec![0.0, 1e-9]), &[(10, vec![1.0, 1.0])]);
        let states = [State::Held(&sw_state)];
        let amperes = vec![
            sw_state
                .amperes
                .iter()
                .map(|(r, v)| (*r, v.as_slice()))
                .collect(),
        ];
        let ats = Ats {
            states: &states,
            amperes,
            dc: &[],
            switching: &[0],
        };
        let into = vec![vec![], vec![]];
        let elig = can_superpose_exit_run(
            &pot_net,
            &pot_feeds,
            &pot_comp_feeds,
            &pot_conds,
            &into,
            None,
            true,
            pot_comp.len(),
            &pot_exits,
        )
        .expect("2^26 ratio is eligible for superposition");
        let lm = NetLayerMap::of(&pot_net);
        let mut bounds = PruneBounds::with_rows(lm.num_layers, 1);
        let mut worst_super = Worst {
            section: Store::of(1).expect("sec"),
            cut: Store::of(0).expect("cut"),
            by: Vec::new(),
        };
        measure_single_node_exit_run(
            &pot_net,
            &pot_comp,
            &pot_feeds,
            &pot_comp_feeds,
            &pot_net_limits,
            "typical",
            &pot_conds,
            &ats,
            &into,
            SolveOptions::default(),
            None,
            &pot_exits,
            &elig,
            &lm,
            &mut bounds,
            &mut worst_super,
        )
        .expect("superposition run");

        let mut worst_direct = Worst {
            section: Store::of(1).expect("sec"),
            cut: Store::of(0).expect("cut"),
            by: Vec::new(),
        };
        for exit in &pot_exits {
            let grounded = [exit.nodes[0] as usize];
            let solved = Solved::of(
                &pot_net,
                &pot_comp,
                &pot_comp_feeds.member,
                &grounded,
                &pot_conds,
            )
            .expect("direct solve");
            let run = ExitRun {
                network: &pot_net,
                feeds: &pot_feeds,
                comp: &pot_comp_feeds,
                net: &pot_net_limits,
                named: "typical",
                exit_name: &exit.name,
                options: SolveOptions::default(),
            };
            measure_exit_switching(&run, &solved, &ats, None, None, &mut worst_direct)
                .expect("direct switching");
        }
        assert!(
            worst::over(worst_direct.section.key[0], worst_direct.section.limit[0]),
            "direct weak-edge grounding must exceed limit via potential subtraction"
        );
        assert_eq!(
            worst_super.section.key[0].to_bits(),
            worst_direct.section.key[0].to_bits(),
            "superposition must refine potential-cancellation row to match direct verdict bit-for-bit"
        );
        assert!(worst::over(
            worst_super.section.key[0],
            worst_super.section.limit[0]
        ));
    }

    // 9. Remote-node absolute-potential cancellation: 4-node path with
    //    conductances `[1, 2^-26, 1]` and exits `[3, 2]` (`r_eff_max = 1.0`,
    //    while remote nodes 0–1 sit behind the `2^-26` edge at `V^(0) ~ 2^26`),
    //    `q = 2^-27`, shares `[512.75q, 1 - 514.75q, 2q, 0]`, limit `512.5q`.
    //    `col_v_bound = 2 * ||V^(0)||_inf + r_eff_max * ||b||_1` must detect
    //    the remote potential magnitude and refine exit 1 (`513q > 512.5q`)
    //    to match direct `Solved::of` bit-for-bit.
    {
        let q = 1.0 / ((1u64 << 27) as f64);
        let lim = 512.5 * q;
        let g_weak = 1.0 / ((1u64 << 26) as f64);
        let rem_net = Network {
            net: "remote_pot_cancel".to_string(),
            nodes: 4,
            a: vec![0, 1, 2],
            b: vec![1, 2, 3],
            layers: vec!["m1".to_string()],
            face_layer: vec![0, 0, 0],
            face_factor: vec![1.0, 1.0, 1.0],
            sections: vec![Section::new(
                "m1",
                Span::Axis {
                    axis: Axis::X,
                    at: 50.0,
                    low: 0,
                    high: 100,
                },
            )],
            rows: vec![0],
            columns: vec![0],
            ..Default::default()
        };
        let rem_comp = [0usize, 1, 2, 3];
        let rem_conds = [1.0, g_weak, 1.0];
        let s0 = 512.75 * q;
        let s1 = 1.0 - 514.75 * q;
        let s2 = 2.0 * q;
        let rem_feeds = Feeds {
            nodes: vec![0, 1, 2],
            regions: vec![10],
            node_shares: vec![vec![(0, s0)], vec![(0, s1)], vec![(0, s2)]],
            region_shares: vec![vec![(0, s0), (1, s1), (2, s2)]],
        };
        let mut rem_share = HashMap::new();
        rem_share.insert(0usize, s0 + s1 + s2);
        let rem_wave = Switching {
            i: 0,
            points: 2,
            carried: Ok((1.0, 1.0)),
            switched: vec![true],
        };
        let rem_comp_feeds = ComponentFeeds {
            member: vec![true, true, true, true],
            ons: vec![0, 1, 2],
            dc_here: vec![],
            here: vec![0],
            active: vec![&rem_wave],
            share: rem_share,
        };
        let rem_exits = [
            Exit {
                name: "e3".to_string(),
                nodes: vec![3],
            },
            Exit {
                name: "e2".to_string(),
                nodes: vec![2],
            },
        ];
        let rem_net_limits = Net {
            units: Units {
                per_section: vec![1.0],
                per_cut: vec![],
            },
            dc_section_limits: vec![lim],
            dc_cut_limits: vec![],
            section_limits: vec![lim, f64::NAN, f64::NAN, f64::NAN],
            cut_limits: vec![],
        };
        let sw_state = entering(Some(vec![0.0, 1e-9]), &[(10, vec![1.0, 1.0])]);
        let states = [State::Held(&sw_state)];
        let amperes = vec![
            sw_state
                .amperes
                .iter()
                .map(|(r, v)| (*r, v.as_slice()))
                .collect(),
        ];
        let ats = Ats {
            states: &states,
            amperes,
            dc: &[],
            switching: &[0],
        };
        let into = vec![vec![], vec![], vec![]];
        let elig = can_superpose_exit_run(
            &rem_net,
            &rem_feeds,
            &rem_comp_feeds,
            &rem_conds,
            &into,
            None,
            true,
            rem_comp.len(),
            &rem_exits,
        )
        .expect("4-node 2^26 path is eligible for superposition");
        let lm = NetLayerMap::of(&rem_net);
        let mut bounds = PruneBounds::with_rows(lm.num_layers, 1);
        let mut worst_super = Worst {
            section: Store::of(1).expect("sec"),
            cut: Store::of(0).expect("cut"),
            by: Vec::new(),
        };
        measure_single_node_exit_run(
            &rem_net,
            &rem_comp,
            &rem_feeds,
            &rem_comp_feeds,
            &rem_net_limits,
            "typical",
            &rem_conds,
            &ats,
            &into,
            SolveOptions::default(),
            None,
            &rem_exits,
            &elig,
            &lm,
            &mut bounds,
            &mut worst_super,
        )
        .expect("superposition run");

        let mut worst_direct = Worst {
            section: Store::of(1).expect("sec"),
            cut: Store::of(0).expect("cut"),
            by: Vec::new(),
        };
        for exit in &rem_exits {
            let grounded = [exit.nodes[0] as usize];
            let solved = Solved::of(
                &rem_net,
                &rem_comp,
                &rem_comp_feeds.member,
                &grounded,
                &rem_conds,
            )
            .expect("direct solve");
            let run = ExitRun {
                network: &rem_net,
                feeds: &rem_feeds,
                comp: &rem_comp_feeds,
                net: &rem_net_limits,
                named: "typical",
                exit_name: &exit.name,
                options: SolveOptions::default(),
            };
            measure_exit_switching(&run, &solved, &ats, None, None, &mut worst_direct)
                .expect("direct switching");
        }
        assert_eq!(
            worst_super.section.key[0].to_bits(),
            worst_direct.section.key[0].to_bits(),
            "remote-node potential cancellation must match direct solve bit-for-bit"
        );
        assert_eq!(
            worst::over(worst_super.section.key[0], worst_super.section.limit[0]),
            worst::over(worst_direct.section.key[0], worst_direct.section.limit[0]),
        );
    }

    // 6. Extreme conductance ratio (3-node path `1.0` and `1e-18`): grounding
    //    the middle node is nonsingular while grounding the weak-edge endpoint
    //    rounds `1 + 1e-18 == 1` to an exact singular matrix. `can_superpose_exit_run`
    //    must reject the component so direct per-exit solves surface `Singular`.
    {
        let ill_net = Network {
            net: "ill".to_string(),
            nodes: 3,
            a: vec![0, 1],
            b: vec![1, 2],
            layers: vec!["m1".to_string()],
            face_layer: vec![0, 0],
            face_factor: vec![1.0, 1.0],
            sections: vec![Section::new(
                "m1",
                Span::Axis {
                    axis: Axis::X,
                    at: 50.0,
                    low: 0,
                    high: 100,
                },
            )],
            rows: vec![0],
            columns: vec![0],
            ..Default::default()
        };
        let ill_comp = [0usize, 1, 2];
        let ill_member = vec![true, true, true];
        let ill_conds = [1.0, 1e-18];
        assert!(
            Solved::of(&ill_net, &ill_comp, &ill_member, &[1], &ill_conds).is_ok(),
            "grounding middle node 1 is nonsingular"
        );
        assert!(
            matches!(
                Solved::of(&ill_net, &ill_comp, &ill_member, &[2], &ill_conds),
                Err(solve::Error::Singular)
            ),
            "grounding weak-edge endpoint 2 must hit Solve::Singular"
        );
        let ill_feeds = Feeds {
            nodes: vec![0],
            regions: vec![],
            node_shares: vec![vec![]],
            region_shares: vec![],
        };
        let ill_comp_feeds = ComponentFeeds {
            member: ill_member,
            ons: vec![0],
            dc_here: vec![0],
            here: vec![],
            active: vec![],
            share: HashMap::new(),
        };
        let ill_into = vec![vec![1e-3]];
        let ill_exits = [
            Exit {
                name: "e_mid".to_string(),
                nodes: vec![1],
            },
            Exit {
                name: "e_end".to_string(),
                nodes: vec![2],
            },
        ];
        assert!(
            can_superpose_exit_run(
                &ill_net,
                &ill_feeds,
                &ill_comp_feeds,
                &ill_conds,
                &ill_into,
                None,
                true,
                ill_comp.len(),
                &ill_exits,
            )
            .is_none(),
            "extreme conductance ratio must disqualify superposition so Solve::Singular is preserved"
        );
    }
}
