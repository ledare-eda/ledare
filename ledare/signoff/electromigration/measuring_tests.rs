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
                axis: Axis::X,
                at: 0.0,
                low: 0.0,
                high: 1.0,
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
    let span = |last: f64| Span {
        axis: Axis::X,
        first: 2.0,
        last,
        low: 0.0,
        high: 4.0,
    };
    assert!(covered(&rects, &indexed(&rects), &span(18.0)));
    assert!(!covered(&rects[..1], &indexed(&rects[..1]), &span(18.0)));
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
    each_network(cell, &rules_of(&tech, cell), 1.0, 3.0, None, |n| {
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
/// is the solve's refusal, as solving.py raised it; a current that isn't a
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
    let found = layers(&network, &worst, &Drawn::of(&network, &cell, &[]), &on()).expect("layers");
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
    let along = (first.low + first.high) / 2.0;
    let (x, y) = match first.axis {
        Axis::X => (first.at, along),
        Axis::Y => (along, first.at),
    };
    assert_eq!(
        (w.x_um, w.y_um, w.width_um),
        (x / 1000.0, y / 1000.0, (first.high - first.low) / 1000.0)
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
    let initial = layers(&network, &worst, &drawn, &on()).expect("layers");
    for delta in [1e-10, -1e-10] {
        for store in [&mut worst.section, &mut worst.cut] {
            store.key[0] = 2.0 * (1.0 + delta);
            store.value[0] = 2.0 * (1.0 + delta);
        }
        let found = layers(&network, &worst, &drawn, &on()).expect("layers");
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
    let found = layers(&network, &worst, &drawn, &on()).expect("layers");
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
    let found = layers(&network, &worst, &drawn, &on()).expect("layers");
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
                axis: Axis::X,
                at: 0.0,
                low: 0.0,
                high: 10.0,
            },
            Section {
                layer: "y".to_string(),
                axis: Axis::X,
                at: 0.0,
                low: 0.0,
                high: 10.0,
            },
        ],
        shapes: vec![("x".to_string(), vec![0])],
        ..Default::default()
    };
    let cell = cell_of(&[("x", rect(0, 0, 10, 10), "a")], &[]);
    let worst = kept(&network, 0.5, 0.25);
    let found = layers(&network, &worst, &Drawn::of(&network, &cell, &[]), &on()).expect("layers");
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
    let wave: Wave = (0, vec![vec![]], vec![vec![]]);
    assert_eq!(
        figures_over(&[1.0], 1, &[&wave], &[0], &states),
        Err(Raised::Index(
            "index -1 is out of bounds for axis 0 with size 0".to_string()
        ))
    );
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
        axis: Axis::X,
        at: 0.0,
        low: 0.0,
        high,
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
// (proposals/layout_in_rust.md, step 16j); and the cell of poly_test.py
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
/// each pad. Its contact's region.
fn looped(cell: &mut Sketch, narrow: i64, wide: i64, wide_layer: &str) -> i64 {
    let height = wide + 800 + narrow;
    let region = cell.diffusion("a", centered(1000, height / 2, 360, 360));
    cell.add("m1", rect(0, 0, 2000, height), "a");
    cell.add("m1", rect(22000, 0, 24000, height), "a");
    cell.add("m1", rect(2000, height - narrow, 22000, height), "a");
    cell.add(wide_layer, rect(0, 0, 24000, wide), "a");
    for x in [1000, 23000] {
        cell.add("via1", centered(x, wide / 2, 260, 260), "a");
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
