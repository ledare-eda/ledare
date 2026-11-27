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
/// no problem; where a net's regions have currents of no time, figures.py's
/// ValueError.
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
