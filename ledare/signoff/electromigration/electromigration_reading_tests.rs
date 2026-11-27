// Tests of the crate `electromigration_reading`: the marks that it makes on
// a report, which a caller in Rust reads, as the events that the binding
// gives the Python replay them; its pieces as Python's. report_test.py and
// the parity probe hold its words to the Python's.

use super::*;

/// The text of a str's code points, as the tests replay a mark.
fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
use electromigration_report_rust_proto::ledare::NetCurrent;
use estimated_figure_rust_proto::ledare::EstimatedFigure;

fn wire(value: f64, limit: f64) -> WireCurrent {
    WireCurrent {
        value_ma: value,
        limit_ma: limit,
        ratio: value / limit,
        width_um: 0.5,
        x_um: 1.0,
        y_um: 2.0,
        state: "idle".to_string(),
        condition: "tt".to_string(),
        resistances: "typical".to_string(),
        exit: "out".to_string(),
        shapes: vec!["a".to_string()],
        child: "//t:child".to_string(),
        instance_net: "y".to_string(),
        ..Default::default()
    }
}

fn layer(name: &str, estimate: &str, worst: WireCurrent, over: Vec<WireCurrent>) -> LayerCurrent {
    LayerCurrent {
        layer: name.to_string(),
        worst: buffa::MessageField::some(worst),
        over,
        estimate: estimate.to_string(),
        ..Default::default()
    }
}

/// A report of two nets: vdd's m1 over its limit, twice, of a child's; its
/// contact held by an estimate, once over; vss's m1 under it.
fn report() -> Report {
    let mut judged = wire(3.0, 1.0);
    judged.judged_value_ma = Some(2.5);
    judged.judged_limit_ma = Some(1.0);
    judged.judged_ratio = Some(2.5);
    Report {
        cell: "inv".to_string(),
        pdk: "gf180mcuD".to_string(),
        states: vec!["idle".to_string()],
        declared: vec!["idle".to_string()],
        nets: vec![
            NetCurrent {
                net: "vdd".to_string(),
                amperes: 1e-3,
                layers: vec![
                    layer(
                        "m1",
                        "",
                        wire(2.0, 1.0),
                        vec![wire(2.0, 1.0), wire(1.5, 1.0)],
                    ),
                    layer("contact", "licon", judged.clone(), vec![judged]),
                ],
                ..Default::default()
            },
            NetCurrent {
                net: "vss".to_string(),
                amperes: 1e-4,
                layers: vec![layer("m1", "", wire(0.5, 1.0), Vec::new())],
                ..Default::default()
            },
        ],
        estimated: vec![EstimatedFigure {
            estimate: "licon".to_string(),
            figure: "125 °C: contact".to_string(),
            firmness: "ledare's rough estimate".to_string(),
            held: 1,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `events` made on `report`, as report.py's `_mark` makes them on its
/// message.
fn replayed(report: &mut Report, events: &[Event]) {
    for event in events {
        match event {
            Event::Unchecked(why) => report.unchecked = lossy(why),
            Event::Declined { net, layer, words } => {
                let measured = layer_mut(report, *net, *layer);
                measured.declined = lossy(words);
                unlimited(measured.worst.get_or_insert_default());
                for wire in &mut measured.over {
                    unlimited(wire);
                }
                measured.over.clear();
            }
            Event::Held {
                net,
                layer,
                figure,
                wires,
                worst,
            } => {
                let measured = layer_mut(report, *net, *layer);
                let copies = wires
                    .iter()
                    .map(|h| {
                        let mut copy = match h.source {
                            Some(k) => measured.over[k].clone(),
                            None => (*measured.worst).clone(),
                        };
                        hold(&mut copy, *figure, h);
                        copy
                    })
                    .collect();
                hold(measured.worst.get_or_insert_default(), *figure, worst);
                measured.over = copies;
            }
            Event::Limited { net, layer, figure } => {
                layer_mut(report, *net, *layer)
                    .worst
                    .get_or_insert_default()
                    .limit_ma = *figure;
            }
            Event::Known {
                net,
                layer,
                why,
                at_most,
            } => {
                let measured = layer_mut(report, *net, *layer);
                measured.known = lossy(why);
                measured.at_most = *at_most;
            }
            Event::Inner { net, layer, wire } => {
                let wire = &mut layer_mut(report, *net, *layer).over[*wire];
                wire.inner = wire.child.clone();
            }
        }
    }
}

fn taken(declined: &[(&str, &str)], figures: &[(&str, f64)]) -> Taken {
    let mut taken = Taken::default();
    for (name, why) in declined {
        taken.declined.set(name.as_bytes(), why.as_bytes().to_vec());
    }
    for (name, figure) in figures {
        taken.overridden.set(name.as_bytes(), b"its own".to_vec());
        let mut given = Dict::new();
        given.set(b"", *figure);
        taken.figures.set(name.as_bytes(), given);
    }
    taken
}

fn known(entries: &[(&str, &str, f64)]) -> Vec<((Bytes, Bytes), Known)> {
    entries
        .iter()
        .map(|(net, layer, at_most)| {
            (
                (net.as_bytes().to_vec(), layer.as_bytes().to_vec()),
                Known {
                    at_most: *at_most,
                    why: b"why".to_vec(),
                },
            )
        })
        .collect()
}

#[test]
fn the_node_layers_are_the_rules() {
    assert_eq!(NODE_LAYERS, tech::NODE_LAYERS);
}

#[test]
fn the_report_is_marked_as_its_events_mark_it() {
    // Each mark that the verdict makes on the report here, which the
    // sign-off table's Rust reads, is the mark that its event makes on a
    // copy, as report.py replays them on its message: a declined layer, a
    // layer held to the target's own figure, each listed layer's entry, and
    // a child's wires that its own target lists.
    for (declines, figures) in [
        (vec![("licon", "a reason")], vec![]),
        (vec![], vec![("licon", 2.0)]),
        (vec![], vec![("licon", 0.5)]),
    ] {
        let mut marked = report();
        let mut events = Vec::new();
        let problems = as_taken(&mut marked, &taken(&declines, &figures), &mut events)
            .expect("no division by zero");
        let listed = known(&[
            ("vdd", "m1", 2.5),
            ("vdd", "contact", 9.0),
            ("vss", "m9", 1.0),
        ]);
        let children = vec![(b"//t:child".to_vec(), vec![(b"y".to_vec(), b"m1".to_vec())])];
        let verdict = judge(
            &mut marked,
            b"//t:inv",
            b"",
            &listed,
            &children,
            &mut events,
        )
        .expect("judged");
        let mut copy = report();
        replayed(&mut copy, &events);
        assert_eq!(marked, copy, "{declines:?} {figures:?}");
        assert!(!events.is_empty());
        assert!(
            verdict
                .iter()
                .any(|p| p.starts_with(b"known_violations lists vss: m9")),
            "{problems:?} {verdict:?}"
        );
    }
}

#[test]
fn a_declined_layer_is_unlimited_and_left_out() {
    let mut marked = report();
    let mut events = Vec::new();
    as_taken(
        &mut marked,
        &taken(&[("licon", "its own")], &[]),
        &mut events,
    )
    .expect("taken");
    let contact = &marked.nets[0].layers[1];
    assert_eq!(
        contact.declined,
        "Ledare's rough estimate declined, as its BUILD.bazel lists: its own"
    );
    assert!(contact.over.is_empty());
    assert_eq!(
        (contact.worst.limit_ma, contact.worst.judged_limit_ma),
        (0.0, Some(0.0))
    );
}

#[test]
fn a_figure_of_zero_raises_after_the_marks_before_it() {
    // As Python's float division raised it: of a layer over none of it, its
    // worst's limit set first; of one over it, no mark of the layer.
    let mut under = report();
    under.nets[0].layers[1].worst = buffa::MessageField::some(wire(-1.0, 1.0));
    under.nets[0].layers[1].over.clear();
    let mut events = Vec::new();
    assert_eq!(
        as_taken(&mut under, &taken(&[], &[("licon", 0.0)]), &mut events),
        Err(Refusal::DivisionByZero)
    );
    assert_eq!(
        events,
        vec![Event::Limited {
            net: 0,
            layer: 1,
            figure: 0.0
        }]
    );
    let mut over = report();
    let mut events = Vec::new();
    assert_eq!(
        as_taken(&mut over, &taken(&[], &[("licon", -0.0)]), &mut events),
        Err(Refusal::DivisionByZero)
    );
    assert_eq!(events, Vec::new());
    assert_eq!(over, report());
}

#[test]
fn closeness_is_maths() {
    // `math.isclose(a, b, rel_tol=1e-9)`.
    assert!(close(1.0, 1.0 + 1e-10));
    assert!(!close(1.0, 1.0 + 1e-8));
    assert!(close(f64::INFINITY, f64::INFINITY));
    assert!(!close(f64::INFINITY, 1e308));
    assert!(!close(f64::NAN, f64::NAN));
    assert!(close(0.0, -0.0));
    assert!(!close(0.0, 1e-300));
}

#[test]
fn entries_are_read_by_net_and_layer() {
    let entries = vec![
        (b"X1/a: b: m1".to_vec(), b"w".to_vec(), Some(2.0)),
        (b"vdd: m1".to_vec(), b"v".to_vec(), Some(1.5)),
    ];
    let found = wires_of(&entries).expect("read");
    assert_eq!(found[0].0, (b"X1/a: b".to_vec(), b"m1".to_vec()));
    assert_eq!(found[1].1.at_most, 1.5);
    for bad in [(b"vdd".to_vec(), None), (b"vdd: m1".to_vec(), None)] {
        let (name, at_most) = bad;
        assert_eq!(
            wires_of(&[(name.clone(), b"w".to_vec(), at_most)]),
            Err(cat(&[
                b"electromigration lists ",
                &name,
                b", which isn't a net and a layer with the worst ratio to its limit that it \
                  accepts",
            ]))
        );
    }
}

#[test]
fn a_wire_is_worded_as_pythons() {
    let mut cut = wire(0.12345, 0.1);
    cut.cuts = 2;
    cut.below = "poly".to_string();
    assert_eq!(
        describe(&cut, "licon"),
        "0.123 mA a cut, 2 cuts of licon on poly, at (1.00, 2.00) um, 1.23 of its limit, 0.1; \
         idle at tt, typical resistances, out"
    );
    let mut wide = wire(1.0, 0.0);
    wide.shapes = vec!["a".into(), "b".into(), "c".into(), "d".into()];
    wide.figure = "rms".to_string();
    wide.condition = String::new();
    assert_eq!(
        describe(&wide, "m1"),
        "1 mA per um RMS, m1 0.5 um wide across a, b and 2 more, at (1.00, 2.00) um, which no \
         source limits; idle, typical resistances, out"
    );
    assert_eq!(
        describe_code_points(&wide, b"\xed\xa0\x80")[..32],
        *b"1 mA per um RMS, \xed\xa0\x80 0.5 um wide"
    );
}

#[test]
fn the_summary_counts_its_wires_and_cuts() {
    let said = summary(&report());
    assert!(said.starts_with("Electromigration of inv on gf180mcuD, at a junction of 0 °C"));
    assert!(
        said.ends_with("  3 wires and 0 cuts over their limits"),
        "{said}"
    );
}

#[test]
fn what_an_estimate_held_is_a_count_of_any_sign() {
    // Its layers' counts added up, as Python's ints add up, and true of any
    // but 0, a negative among them, as `bool(held)` reads it.
    let mut held = report();
    held.estimated[0].held = -1;
    let mut events = Vec::new();
    let problems = as_taken(&mut held, &taken(&[], &[("licon", 0.5)]), &mut events).expect("taken");
    assert!(
        problems
            .iter()
            .all(|p| !p.ends_with(b"held nothing in the block to it: remove it")),
        "{problems:?}"
    );
    let mut cancelled = report();
    cancelled.estimated[0].held = -1;
    cancelled.estimated.push(cancelled.estimated[0].clone());
    cancelled.estimated[1].held = 1;
    let problems =
        as_taken(&mut cancelled, &taken(&[], &[("licon", 0.5)]), &mut events).expect("taken");
    assert!(
        problems[0].ends_with(b"held nothing in the block to it: remove it"),
        "{problems:?}"
    );
}

#[test]
fn a_decline_of_an_estimate_that_the_report_doesnt_name_says_ledares() {
    let mut declined = report();
    declined.estimated.clear();
    let mut events = Vec::new();
    as_taken(&mut declined, &taken(&[("licon", "why")], &[]), &mut events).expect("taken");
    assert_eq!(
        declined.nets[0].layers[1].declined,
        "Ledare's estimate declined, as its BUILD.bazel lists: why"
    );
}

#[test]
fn a_layer_is_held_to_its_own_figure_by_what_exceeds_it() {
    // Of the wires over the figure, those whose judged value is more than
    // it, not one at it; each copy's judged ratio of its judged value.
    let mut held = report();
    let contact = &mut held.nets[0].layers[1];
    contact.over.push((*contact.worst).clone());
    contact.over[1].judged_value_ma = Some(2.0);
    let mut events = Vec::new();
    as_taken(&mut held, &taken(&[], &[("licon", 2.0)]), &mut events).expect("taken");
    let contact = &held.nets[0].layers[1];
    assert_eq!(contact.over.len(), 1);
    assert_eq!(
        (
            contact.over[0].judged_limit_ma,
            contact.over[0].judged_ratio
        ),
        (Some(2.0), Some(1.25))
    );
    assert_eq!(contact.worst.judged_ratio, Some(1.25));
}

#[test]
fn a_problem_is_said_once() {
    // Two layers held by one estimate, its own figure each layer's limit:
    // said once, as `dict.fromkeys` keeps it.
    let mut twice = report();
    let contact = twice.nets[0].layers[1].clone();
    twice.nets[1].layers.push(contact);
    let mut events = Vec::new();
    let problems =
        as_taken(&mut twice, &taken(&[], &[("licon", 1.0)]), &mut events).expect("taken");
    let own: Vec<_> = problems
        .iter()
        .filter(|p| p.starts_with(b"the target gives licon's own figure"))
        .collect();
    assert_eq!(own.len(), 1, "{problems:?}");
}

#[test]
fn closeness_holds_at_its_bound() {
    // A difference of exactly 1e-9 of the larger, which `math.isclose`
    // takes as close.
    assert!(close(4599999995400000.0, 4600000000000000.0));
    assert!(close(4600000000000000.0, 4599999995400000.0));
}

#[test]
fn the_entries_read_the_last_net_of_a_name_in_their_order() {
    // A net named twice: an entry reads the last, as a dict of them keeps
    // it; and the entries said in the order of their nets, then layers.
    let mut twice = report();
    let mut last = twice.nets[1].clone();
    last.net = "vdd".to_string();
    last.layers[0].layer = "m7".to_string();
    twice.nets.push(last);
    let mut events = Vec::new();
    let listed = known(&[
        ("vdd", "m1", 9.0),
        ("vdd", "m7", 9.0),
        ("a", "z", 1.0),
        ("b", "y", 1.0),
    ]);
    let problems = known_problems(&mut twice, &listed, &mut events).expect("judged");
    let said: Vec<String> = problems
        .iter()
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    assert!(
        said[0].starts_with("known_violations lists a: z,"),
        "{said:?}"
    );
    assert!(
        said[1].starts_with("known_violations lists b: y,"),
        "{said:?}"
    );
    assert!(
        said[2].starts_with("known_violations lists vdd: m1, but vdd has no current on m1"),
        "{said:?}"
    );
    assert!(
        said[3].starts_with("known_violations lists vdd: m7, whose worst"),
        "{said:?}"
    );
}

#[test]
fn a_layer_at_what_its_entry_accepts_passes() {
    let mut marked = report();
    let mut events = Vec::new();
    let problems =
        known_problems(&mut marked, &known(&[("vdd", "m1", 2.0)]), &mut events).expect("judged");
    assert!(
        problems.iter().all(|p| !p.starts_with(b"vdd: m1 is")),
        "{problems:?}"
    );
}

#[test]
fn a_limit_of_no_number_is_said_as_one() {
    // A NaN limit, or a negative one, true as Python's truth of a float
    // reads it; and a NaN derating said.
    for limit in [f64::NAN, -1.0] {
        let said = describe(&wire(1.0, limit), "m1");
        assert!(said.contains(" of its limit, "), "{said}");
    }
    let mut nan = report();
    nan.estimated[0].figure = "125 °C".to_string();
    nan.estimated_derating = f64::NAN;
    assert!(summary(&nan).contains(", at a derating of nan of the PDK's hottest"));
}

#[test]
fn an_errors_lines_are_pythons() {
    // `str.splitlines`: at "\r\n", a vertical tab and a line separator too.
    let mut error = report();
    error.error = "a\r\nb\u{b}c\u{2028}d".to_string();
    let mut events = Vec::new();
    let problems = judge(&mut error, b"//t:inv", b"", &[], &[], &mut events).expect("judged");
    assert_eq!(
        problems[..4],
        [b"a".to_vec(), b"b".to_vec(), b"c".to_vec(), b"d".to_vec()]
    );
}

#[test]
fn an_opt_out_marks_the_report_unchecked() {
    let mut opted = report();
    opted.declared.clear();
    let mut events = Vec::new();
    judge(&mut opted, b"//t:inv", b"logic", &[], &[], &mut events).expect("judged");
    assert_eq!(opted.unchecked, "logic");
    assert_eq!(events, vec![Event::Unchecked(b"logic".to_vec())]);
}

#[test]
fn a_why_that_isnt_a_str_marks_nothing() {
    // A listed layer's why of a lone surrogate's code points, which the
    // Python's message refuses before either field changes: the report
    // here left as it was, the layer neither known nor pinned (Sol's review
    // of !1367).
    let mut marked = report();
    let mut events = Vec::new();
    let mut listed = known(&[("vdd", "m1", 2.5)]);
    listed[0].1.why = b"\xed\xa0\x80".to_vec();
    assert_eq!(
        known_problems(&mut marked, &listed, &mut events),
        Err(Refusal::Unencodable)
    );
    assert_eq!(marked, report());
    assert!(matches!(
        events[..],
        [Event::Known {
            net: 0,
            layer: 0,
            ..
        }]
    ));
    // Of an opt-out and of a decline alike.
    let mut opted = report();
    opted.declared.clear();
    assert_eq!(
        judge(
            &mut opted,
            b"//t:inv",
            b"\xed\xa0\x80",
            &[],
            &[],
            &mut Vec::new()
        ),
        Err(Refusal::Unencodable)
    );
    let mut declined = report();
    declined.declared.clear();
    assert_eq!(
        as_taken(
            &mut declined,
            &taken(&[("licon", "\u{fffd}")], &[]),
            &mut Vec::new()
        )
        .map(|_| ()),
        Ok(())
    );
    let mut lone = taken(&[], &[]);
    lone.declined.set(b"licon", b"\xed\xa0\x80".to_vec());
    let mut declined = report();
    assert_eq!(
        as_taken(&mut declined, &lone, &mut Vec::new()),
        Err(Refusal::Unencodable)
    );
    assert_eq!(declined, report());
}
