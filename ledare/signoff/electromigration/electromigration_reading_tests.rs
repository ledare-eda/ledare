// Tests of the crate `electromigration_reading`: the marks that it makes on
// a report, which a caller in Rust reads, as the events that the binding
// gave the Python replayed them; its pieces as Python's; and what fails a
// report by what a target lists, of the check's fixtures' reports and of
// reports made here, a report as the target takes Ledare's estimates, the
// report in words, and a child's wires that its own target lists, as
// report_test.py held them before its cases moved here (16i-14b); it held
// the binding alone until 16i-15j deleted both.

use super::*;
use signoff_fixtures::pool_report;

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

/// The package whose fixtures' reports the tests read.
const FIXTURES: &str = "ledare/signoff/electromigration";

/// The check's program's report of the fixture `fixture`, as its action
/// wrote it (electromigration_fixtures.py).
fn fixture_report(fixture: &str) -> Report {
    pool_report(FIXTURES, fixture, CHECK)
}

/// The typical condition of the tests' wires.
const TT: &str = "tt, 125 °C, vdd 3.3 V";

/// A wire over its limit, m1 0.4 um wide at 1.5 mA per um, at the typical
/// condition.
fn shortfall() -> WireCurrent {
    WireCurrent {
        value_ma: 1.5,
        limit_ma: 1.0,
        ratio: 1.5,
        figure: "average".to_string(),
        width_um: 0.4,
        x_um: 1.0,
        y_um: 2.0,
        state: "on".to_string(),
        condition: TT.to_string(),
        resistances: "typical".to_string(),
        exit: "the pin".to_string(),
        shapes: vec!["(0, 0)-(10, 0.4) um".to_string()],
        ..Default::default()
    }
}

/// `problems` as text.
fn said(problems: &[Bytes]) -> Vec<String> {
    problems.iter().map(|p| lossy(p)).collect()
}

/// At 20 mA the inverter's supplies' wires fall short at every condition
/// of its use (`inverter_over`): unlisted, each fails, named as
/// known_violations lists it; listed with the worst ratio accepted, they
/// pass, and each listed layer is marked; judged again with one entry
/// tighter than its worst, that one fails. At 0.1 mA (`inverter`) none
/// falls short, so the entry of the first shortfall fails, and so does one
/// that names nothing.
#[test]
fn shortfalls_and_what_lists_them() {
    let mut report = fixture_report("inverter_over_gf180mcuD");
    assert_eq!(report.error, "");
    let mut short: Vec<(String, String, f64)> = (report.nets.iter())
        .flat_map(|net| {
            (net.layers.iter())
                .filter(|m| !m.over.is_empty())
                .map(|m| (net.net.clone(), m.layer.clone(), m.worst.ratio))
        })
        .collect();
    // As Python sorts tuples of a net, a layer and a ratio.
    short.sort_by(|a, b| {
        (
            listing::code_points(a.0.as_bytes()),
            listing::code_points(a.1.as_bytes()),
        )
            .cmp(&(
                listing::code_points(b.0.as_bytes()),
                listing::code_points(b.1.as_bytes()),
            ))
            .then(a.2.total_cmp(&b.2))
    });
    assert!(!short.is_empty());
    assert!(short.iter().all(|(_, _, ratio)| *ratio > 1.0), "{short:?}");
    let unlisted = known_problems(&mut report, &[], &mut Vec::new()).expect("judged");
    let mut named: Vec<String> = said(&unlisted)
        .iter()
        .map(|p| {
            let (item, _) = p
                .split_once(
                    " is over its limit, which known_violations doesn't list on gf180mcuD: ",
                )
                .expect("a shortfall that its target doesn't list");
            item.to_string()
        })
        .collect();
    named.sort();
    let mut items: Vec<String> = short.iter().map(|(n, l, _)| format!("{n}: {l}")).collect();
    items.sort();
    assert_eq!(named, items);
    let accepted: Vec<(&str, &str, f64)> = (short.iter())
        .map(|(n, l, ratio)| (n.as_str(), l.as_str(), ratio * 1.01))
        .collect();
    let problems = known_problems(&mut report, &known(&accepted), &mut Vec::new());
    assert_eq!(problems, Ok(Vec::new()));
    let (net, layer, ratio) = &short[0];
    let at = report
        .nets
        .iter()
        .position(|n| &n.net == net)
        .expect("its net");
    let listed = (report.nets[at].layers.iter())
        .find(|m| &m.layer == layer)
        .expect("its layer");
    assert_eq!(
        (listed.known.as_str(), listed.at_most),
        ("why", ratio * 1.01)
    );
    // The same report judged again, one entry tighter than its worst.
    let mut tight = accepted.clone();
    tight[0].2 = ratio * 0.99;
    let problems = known_problems(&mut report, &known(&tight), &mut Vec::new());
    let problems = said(&problems.expect("judged"));
    assert_eq!(problems.len(), 1, "{problems:?}");
    let more = format!(
        "more than the {} that known_violations accepts",
        format_g(ratio * 0.99)
    );
    assert!(problems[0].contains(&more), "{problems:?}");
    let mut quiet = fixture_report("inverter_gf180mcuD");
    let stale = known_problems(
        &mut quiet,
        &known(&[(net.as_str(), layer.as_str(), *ratio)]),
        &mut Vec::new(),
    );
    let stale = said(&stale.expect("judged"));
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(stale[0].contains("remove it from the list"), "{stale:?}");
    let missing = known_problems(
        &mut quiet,
        &known(&[("a", "m1", 2.0), ("vdd", "m5", 2.0)]),
        &mut Vec::new(),
    );
    assert_eq!(
        said(&missing.expect("judged")),
        [
            format!(
                "known_violations lists a: m1, but a carries no current in {}'s wires",
                quiet.cell
            ),
            "known_violations lists vdd: m5, but vdd has no current on m5".to_string(),
        ]
    );
}

/// A wire that names a place among tied ones gives the judged figures
/// apart (`judged_*`), which its entry's bound is held to, not the named
/// place's own.
#[test]
fn the_judged_figures_are_what_the_judge_reads() {
    let named = WireCurrent {
        value_ma: 1.2,
        limit_ma: 1.0,
        ratio: 1.2,
        judged_value_ma: Some(1.2000003),
        judged_limit_ma: Some(1.0),
        judged_ratio: Some(1.2000003),
        ..shortfall()
    };
    let mut report = Report {
        cell: "c".to_string(),
        pdk: "gf180mcuD".to_string(),
        nets: vec![NetCurrent {
            net: "vdd".to_string(),
            layers: vec![layer("m1", "", named.clone(), vec![named.clone()])],
            ..Default::default()
        }],
        ..Default::default()
    };
    let problems = known_problems(
        &mut report,
        &known(&[("vdd", "m1", 1.2000001)]),
        &mut Vec::new(),
    );
    let problems = said(&problems.expect("judged"));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("more than the 1.2 that known_violations accepts"),
        "{problems:?}"
    );
    // The judged figures of the report's worst, as the judge left it.
    assert_eq!(
        judged_of(&report.nets[0].layers[0].worst),
        (1.2000003, 1.0, 1.2000003)
    );
    assert_eq!(judged_of(&shortfall()), (1.5, 1.0, 1.5));
}

/// An entry of a layer whose worst no source limits fails, and marks it.
#[test]
fn a_listed_layer_that_no_source_limits() {
    let unlimited = WireCurrent {
        limit_ma: 0.0,
        ratio: 0.0,
        ..shortfall()
    };
    let mut report = Report {
        cell: "c".to_string(),
        nets: vec![NetCurrent {
            net: "a".to_string(),
            layers: vec![layer("capm", "", unlimited, Vec::new())],
            ..Default::default()
        }],
        ..Default::default()
    };
    let problems = known_problems(&mut report, &known(&[("a", "capm", 2.0)]), &mut Vec::new());
    assert_eq!(
        said(&problems.expect("judged")),
        ["known_violations lists a: capm, but no source limits capm"]
    );
    let capm = &report.nets[0].layers[0];
    assert_eq!((capm.known.as_str(), capm.at_most), ("why", 2.0));
}

/// An estimate of Ledare's that held `held` layers at `figure`, a column
/// ("125 °C") or a layer's ("125 °C: contact").
fn estimated(name: &str, figure: &str, held: i32) -> EstimatedFigure {
    EstimatedFigure {
        hazard: CHECK.to_string(),
        figure: figure.to_string(),
        estimate: name.to_string(),
        phrase: "a test's".to_string(),
        firmness: "Ledare's rough estimate".to_string(),
        estimated: "Ledare's roughly estimated".to_string(),
        basis: "another PDK's figure".to_string(),
        source: "another PDK's".to_string(),
        missing: "the PDK gives none".to_string(),
        held,
        ..Default::default()
    }
}

/// A report at 125 °C whose vdd m1 the column at 125 °C held at 0.9 of its
/// limit, Ledare's derating 0.374, and whose vdd contact the contact's
/// figure held at 0.12 of 0.18 mA, one cut.
fn estimated_report() -> Report {
    let column = WireCurrent {
        value_ma: 0.9,
        limit_ma: 1.0,
        ratio: 0.9,
        ..shortfall()
    };
    let contact = WireCurrent {
        value_ma: 0.12,
        limit_ma: 0.18,
        ratio: 0.12 / 0.18,
        cuts: 1,
        ..shortfall()
    };
    Report {
        cell: "c".to_string(),
        pdk: "sky130A".to_string(),
        temperature_c: 125.0,
        limits_c: 125.0,
        activities: vec!["cycling".to_string()],
        declared: vec!["the activity cycling".to_string()],
        estimated_derating: 0.374,
        nets: vec![NetCurrent {
            net: "vdd".to_string(),
            layers: vec![
                layer("m1", "estimated_column", column, Vec::new()),
                layer("contact", "estimated_contact", contact, Vec::new()),
            ],
            ..Default::default()
        }],
        estimated: vec![
            estimated("estimated_column", "125 °C", 1),
            estimated("estimated_contact", "125 °C: contact", 1),
        ],
        ..Default::default()
    }
}

/// Whether `a` and `b` are alike to `places` decimal places, as Python's
/// `assertAlmostEqual` holds them, by seven unless told: equal, or
/// `round(abs(a - b), places) == 0`, the difference correctly rounded as
/// `f"{diff:.{places}f}"` rounds it.
fn almost_equal(a: f64, b: f64, places: usize) -> bool {
    a == b
        || format_fixed((a - b).abs(), places)
            .bytes()
            .all(|c| c == b'0' || c == b'.')
}

#[test]
fn almost_equal_is_pythons() {
    // `unittest`'s answers, case by case.
    for (a, b, alike) in [
        (1.2, 1.2 + 7.5e-8, false),
        (1.2, 1.2 + 4e-8, true),
        (0.0, 5e-8, true),
        (0.0, 4.9999999e-8, true),
        (0.0, 5.0000001e-8, false),
        (0.4, 0.4 + 6e-8, false),
        (1.2, 1.2 - 9.9e-8, false),
    ] {
        assert_eq!(almost_equal(a, b, 7), alike, "{a} {b}");
    }
}

/// The verdict of `report`, its target "//t:c", which opts out of nothing,
/// of `listed`'s entries.
fn judged(report: &mut Report, listed: &[(&str, &str, f64)]) -> Vec<String> {
    let problems = judge(report, b"//t:c", b"", &known(listed), &[], &mut Vec::new());
    said(&problems.expect("judged"))
}

/// Ledare's estimates as they are: nothing wrong, and nothing fails.
#[test]
fn a_report_as_ledares_estimates_hold_it() {
    let mut report = estimated_report();
    let taken = as_taken(&mut report, &taken(&[], &[]), &mut Vec::new());
    assert_eq!(taken, Ok(Vec::new()));
    assert_eq!(judged(&mut report, &[]), Vec::<String>::new());
}

/// A layer's estimate declined leaves it unchecked, its limit none, with
/// the reason; an entry of it is refused.
#[test]
fn a_layers_figure_declined_leaves_it_unchecked() {
    let mut report = estimated_report();
    let declines = taken(&[("estimated_contact", "why")], &[]);
    assert_eq!(
        as_taken(&mut report, &declines, &mut Vec::new()),
        Ok(Vec::new())
    );
    let contact = &report.nets[0].layers[1];
    assert_eq!(
        contact.declined,
        "Ledare's rough estimate declined, as its BUILD.bazel lists: why"
    );
    assert_eq!((contact.worst.limit_ma, contact.worst.ratio), (0.0, 0.0));
    let problems = known_problems(
        &mut report,
        &known(&[("vdd", "contact", 2.0)]),
        &mut Vec::new(),
    );
    assert_eq!(
        said(&problems.expect("judged")),
        [
            "known_violations lists vdd: contact, but the target declines estimated_contact, \
             which alone limits contact"
        ]
    );
    assert!(summary(&report).contains("declined, as its BUILD.bazel lists: why"));
}

/// A layer's own figure holds it: a stricter one puts its worst cut over,
/// which fails unless listed; a looser one, under.
#[test]
fn a_layers_own_figure_holds_it() {
    let mut report = estimated_report();
    let stricter = taken(&[], &[("estimated_contact", 0.1)]);
    assert_eq!(
        as_taken(&mut report, &stricter, &mut Vec::new()),
        Ok(Vec::new())
    );
    let contact = report.nets[0].layers[1].clone();
    assert_eq!(contact.worst.limit_ma, 0.1);
    assert!(
        almost_equal(contact.worst.ratio, 1.2, 7),
        "{}",
        contact.worst.ratio
    );
    assert_eq!(contact.over.len(), 1);
    assert_eq!(
        judged(&mut report, &[]),
        [format!(
            "vdd: contact is over its limit, which known_violations doesn't list on sky130A: {}",
            describe(&contact.worst, "contact")
        )]
    );
    assert_eq!(
        judged(&mut report, &[("vdd", "contact", 1.3)]),
        Vec::<String>::new()
    );
    let mut looser = estimated_report();
    looser.nets[0].layers[1].over.push(WireCurrent {
        value_ma: 0.2,
        cuts: 1,
        ..shortfall()
    });
    let figure = taken(&[], &[("estimated_contact", 0.3)]);
    as_taken(&mut looser, &figure, &mut Vec::new()).expect("taken");
    let contact = &looser.nets[0].layers[1];
    assert!(contact.over.is_empty());
    assert!(
        almost_equal(contact.worst.ratio, 0.4, 7),
        "{}",
        contact.worst.ratio
    );
}

/// The column's derating, which the pool's actions took, holds the report
/// as it is; its own figure, Ledare's, is refused, as is a layer's.
#[test]
fn a_columns_figure_was_the_actions() {
    let mut report = estimated_report();
    let column = taken(&[], &[("estimated_column", 0.5)]);
    assert_eq!(
        as_taken(&mut report, &column, &mut Vec::new()),
        Ok(Vec::new())
    );
    assert_eq!(report.nets[0].layers[0].worst.ratio, 0.9);
    for (name, figure) in [("estimated_column", 0.374), ("estimated_contact", 0.18)] {
        let own = taken(&[], &[(name, figure)]);
        let problems = as_taken(&mut estimated_report(), &own, &mut Vec::new());
        assert_eq!(
            said(&problems.expect("taken")),
            [format!(
                "the target gives {name}'s own figure, {figure}, on sky130A: a block overrides \
                 an estimate with a figure of its own, or takes it"
            )]
        );
    }
}

/// A decline or an override of an estimate that held nothing, or that the
/// report doesn't name, as where nothing was measured: a use that a
/// declined column leaves uncovered, or a block whose spec declares no DC
/// state and no activity.
#[test]
fn what_nothing_rests_on_is_refused() {
    let mut report = estimated_report();
    report.estimated[1].held = 0;
    let declines = taken(
        &[("estimated_contact", "why"), ("estimated_none", "why")],
        &[],
    );
    let problems = as_taken(&mut report, &declines, &mut Vec::new());
    assert_eq!(
        said(&problems.expect("taken")),
        [
            "the target declines estimated_contact on sky130A, but the electromigration check \
             held nothing in the block to it: remove it",
            "the target declines estimated_none on sky130A, which the electromigration check \
             didn't hold: remove it",
        ]
    );
    let mut uncovered = Report {
        cell: "c".to_string(),
        pdk: "sky130A".to_string(),
        declared: vec!["the activity cycling".to_string()],
        error: "no source covers sky130A at 125 °C".to_string(),
        ..Default::default()
    };
    let column = taken(&[("estimated_column", "why")], &[]);
    let problems = as_taken(&mut uncovered, &column, &mut Vec::new());
    assert_eq!(
        said(&problems.expect("taken")),
        [
            "the target declines estimated_column on sky130A, which the electromigration check \
             didn't hold: remove it"
        ]
    );
    assert_eq!(
        judged(&mut uncovered, &[]),
        ["no source covers sky130A at 125 °C"]
    );
    let mut unchecked = Report {
        cell: "c".to_string(),
        pdk: "sky130A".to_string(),
        unchecked: "its spec declares no DC state and no activity: why; why".to_string(),
        ..Default::default()
    };
    let both = taken(
        &[("estimated_column", "why")],
        &[("estimated_contact", 0.2)],
    );
    let problems = as_taken(&mut unchecked, &both, &mut Vec::new());
    assert_eq!(
        said(&problems.expect("taken")),
        [
            "the target declines estimated_column on sky130A, which the electromigration check \
             didn't hold: remove it",
            "the target overrides estimated_contact on sky130A, which the electromigration \
             check didn't hold: remove it",
        ]
    );
}

/// A wire across its shapes, a compact array of cuts on a device's node,
/// and a cut that no source limits, for people.
#[test]
fn a_wire_or_a_cut_in_words() {
    let mut wide = shortfall();
    wide.shapes.extend(["s2", "s3", "s4"].map(String::from));
    assert_eq!(
        describe(&wide, "m1"),
        format!(
            "1.5 mA per um, m1 0.4 um wide across (0, 0)-(10, 0.4) um, s2 and 2 more, at (1.00, \
             2.00) um, 1.50 of its limit, 1; on at {TT}, typical resistances, the pin"
        )
    );
    let cuts = WireCurrent {
        value_ma: 0.3,
        limit_ma: 0.18,
        ratio: 0.3 / 0.18,
        figure: "bidirectional".to_string(),
        cuts: 4,
        below: "diff".to_string(),
        x_um: 0.5,
        y_um: 0.25,
        state: "cycling".to_string(),
        resistances: "high".to_string(),
        exit: "the pin".to_string(),
        ..Default::default()
    };
    assert_eq!(
        describe(&cuts, "contact"),
        "0.3 mA a cut averaged over the direction with the higher peak, 4 cuts of contact on \
         diff, at (0.50, 0.25) um, 1.67 of its limit, 0.18; cycling, high resistances, the pin"
    );
    let unlimited = WireCurrent {
        value_ma: 0.02,
        figure: "rms".to_string(),
        cuts: 1,
        below: "m1".to_string(),
        state: "cycling".to_string(),
        resistances: "low".to_string(),
        exit: "the pin".to_string(),
        ..Default::default()
    };
    assert_eq!(
        describe(&unlimited, "via1"),
        "0.02 mA a cut RMS, 1 cut of via1, at (0.00, 0.00) um, which no source limits; \
         cycling, low resistances, the pin"
    );
}

/// A report's states and activities, at their conditions; each net's
/// current, each layer's worst, how many wires or cuts are over the limit,
/// some in children's cells, and what the target lists; and what has no way
/// out as drawn.
#[test]
fn a_reports_summary() {
    let cut = WireCurrent {
        cuts: 4,
        below: "m1".to_string(),
        width_um: 0.0,
        ..shortfall()
    };
    let in_child = WireCurrent {
        inner: "//t:child".to_string(),
        ..shortfall()
    };
    let one_cut = WireCurrent {
        cuts: 1,
        below: "m1".to_string(),
        ..shortfall()
    };
    let mut m1 = layer("m1", "", shortfall(), vec![shortfall(), in_child]);
    m1.known = "why".to_string();
    m1.at_most = 2.0;
    let report = Report {
        cell: "c".to_string(),
        pdk: "gf180mcuD".to_string(),
        temperature_c: 100.0,
        limits_c: 110.0,
        states: vec!["on".to_string()],
        activities: vec!["cycling".to_string()],
        conditions: "tt, passives tt, 100 °C, vdd 3.3 V".to_string(),
        error: "the first\nthe second".to_string(),
        nets: vec![NetCurrent {
            net: "a".to_string(),
            amperes: 2e-3,
            layers: vec![
                m1,
                layer("via1", "", cut.clone(), vec![cut.clone(), one_cut]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let lines: Vec<String> = summary(&report).lines().map(String::from).collect();
    assert_eq!(
        lines,
        [
            "Electromigration of c on gf180mcuD, at a junction of 100 °C, held to the limits of \
             110 °C; the DC state on, the activity cycling at tt, passives tt, 100 °C, vdd 3.3 V"
                .to_string(),
            "  a: 2 mA at most".to_string(),
            format!(
                "    m1: {}; 2 wires over the limit, some in children's cells whose targets list \
                 them too: //t:child; known, at most 2: why",
                describe(&shortfall(), "m1")
            ),
            format!(
                "    via1: {}; 5 cuts over the limit",
                describe(&cut, "via1")
            ),
            "  2 wires and 5 cuts over their limits".to_string(),
            "  Current with no way out as drawn:".to_string(),
            "    the first".to_string(),
            "    the second".to_string(),
        ]
    );
}

/// A report unchecked, or not measured, says only so.
#[test]
fn a_report_unchecked_or_not_measured() {
    let unchecked = Report {
        cell: "c".to_string(),
        pdk: "sky130A".to_string(),
        unchecked: "no spec yet".to_string(),
        ..Default::default()
    };
    assert_eq!(
        summary(&unchecked),
        "Electromigration of c on sky130A: unchecked: no spec yet"
    );
    let failed = Report {
        cell: "c".to_string(),
        pdk: "sky130A".to_string(),
        error: "no lifetime".to_string(),
        ..Default::default()
    };
    assert_eq!(
        summary(&failed),
        "Electromigration of c on sky130A: not measured: no lifetime"
    );
}

/// A wire that a child's cell holds whole, its child named by the check's
/// program where the child is placed at its parameters (check.rs's
/// `mark_children`), is marked with the child's target where that target
/// lists its net, as the child names it, and its layer; not one of the
/// parent's own, one on a layer that the child doesn't list, one of an
/// instance that isn't a block, nor any of a child at other parameters,
/// which the program names no target.
#[test]
fn marked_where_the_childs_target_lists_its_net_and_layer() {
    let placed = |instance: &str, net: &str, child: &str| WireCurrent {
        instance: instance.to_string(),
        instance_net: net.to_string(),
        child: child.to_string(),
        ..shortfall()
    };
    let listed = vec![(
        b"//t:inverter".to_vec(),
        vec![
            (b"vdd".to_vec(), b"m1".to_vec()),
            (b"vss".to_vec(), b"m1".to_vec()),
        ],
    )];
    for target in ["//t:inverter", ""] {
        let m1 = vec![
            placed("X1", "vdd", target),
            shortfall(),
            placed("X2", "vss", target),
            placed("X9", "vdd", ""),
        ];
        let m2 = vec![placed("X1", "vdd", target)];
        let mut report = Report {
            nets: vec![NetCurrent {
                net: "vdd".to_string(),
                layers: vec![
                    layer("m1", "", shortfall(), m1),
                    layer("m2", "", shortfall(), m2),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        mark_inner(&mut report, &listed, &mut Vec::new());
        let inner = |l: usize| -> Vec<String> {
            (report.nets[0].layers[l].over.iter())
                .map(|w| w.inner.clone())
                .collect()
        };
        assert_eq!(inner(0), [target, "", target, ""], "{target}");
        assert_eq!(inner(1), [""], "{target}");
    }
}

/// The fixtures' targets (electromigration_fixtures.py).
const INVERTER: &str = "//t:inverter";
const CHAIN: &str = "//t:chain";

/// The PDK of the fixtures but where named.
const GF180: &str = "gf180mcuD";

/// The report of the fixture `case` on `pdk`, `target`'s, judged as its
/// test judges it, which opts out for `no_check` and lists `listed`, its
/// children's targets listing `children`'s nets and layers: the report as
/// the verdict marked it, and what fails it.
fn judged_fixture(
    case: &str,
    pdk: &str,
    target: &str,
    no_check: &str,
    listed: &[(&str, &str, f64)],
    children: &[(&str, &[(&str, &str)])],
) -> (Report, Vec<String>) {
    let mut report = fixture_report(&format!("{case}_{pdk}"));
    let children: Vec<(Bytes, Vec<(Bytes, Bytes)>)> = (children.iter())
        .map(|(child, wires)| {
            let wires = (wires.iter())
                .map(|(net, layer)| (net.as_bytes().to_vec(), layer.as_bytes().to_vec()))
                .collect();
            (child.as_bytes().to_vec(), wires)
        })
        .collect();
    let problems = judge(
        &mut report,
        target.as_bytes(),
        no_check.as_bytes(),
        &known(listed),
        &children,
        &mut Vec::new(),
    );
    (report, said(&problems.expect("judged")))
}

/// What `report` gives of `net`'s `layer`.
fn layer_of<'r>(report: &'r Report, net: &str, layer: &str) -> &'r LayerCurrent {
    let found = (report.nets.iter())
        .find(|n| n.net == net)
        .expect("the net");
    (found.layers.iter())
        .find(|m| m.layer == layer)
        .expect("the layer")
}

/// The shared verdict on the opt-out (pool_reading.rs), by the check's key
/// and what it reads; with it, the report is unchecked, and a listed layer
/// is stale (check_test.py's case, before it moved).
#[test]
fn the_opt_out_is_strict_both_ways() {
    let (_, problems) = judged_fixture("inverter", GF180, INVERTER, "logic", &[], &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains(
            "//t:inverter's unchecked names electromigration ('logic'), but its spec declares \
             the DC state midway, at which the check reads its wires' and cuts' currents"
        ),
        "{problems:?}"
    );
    let (report, problems) = judged_fixture("idle", GF180, INVERTER, "logic", &[], &[]);
    assert_eq!((report.unchecked.as_str(), problems.len()), ("logic", 0));
    assert_eq!(
        summary(&report),
        format!(
            "Electromigration of {} on gf180mcuD: unchecked: logic",
            report.cell
        )
    );
    let listed = [("vdd", "m1", 2.0)];
    let (_, problems) = judged_fixture("idle", GF180, INVERTER, "logic", &listed, &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains(
            "known_violations lists vdd: m1, which the check doesn't measure on gf180mcuD: logic"
        ),
        "{problems:?}"
    );
}

/// A cell that places others is measured flat, its children's wires
/// carrying their currents, on its nets as it names it; its target's
/// opt-out stays strict, and a shortfall listed that isn't fails.
#[test]
fn a_block_of_blocks() {
    let (report, problems) = judged_fixture("chain", GF180, CHAIN, "", &[], &[]);
    assert_eq!(
        (report.unchecked.as_str(), problems.len()),
        ("", 0),
        "{problems:?}"
    );
    let mut nets: Vec<&str> = report.nets.iter().map(|n| n.net.as_str()).collect();
    nets.sort();
    assert_eq!(nets, ["mid", "vdd", "vss", "y"]);
    for (net, expected) in [("vdd", 0.15), ("vss", 0.15), ("mid", 0.05), ("y", 0.1)] {
        let found = report.nets.iter().find(|n| n.net == net).expect("the net");
        let milliamperes = found.amperes / 1e-3;
        assert!(
            almost_equal(milliamperes, expected, 9),
            "{net}: {milliamperes}"
        );
    }
    // The stages' rails are theirs, X2's carrying the more; the wire across
    // them, which joins vdd's straps to its pin, is the chain's.
    let rail = &layer_of(&report, "vdd", "m1").worst;
    assert_eq!(
        (rail.instance.as_str(), rail.instance_net.as_str()),
        ("X2", "vdd")
    );
    let wire = &layer_of(&report, "vdd", "m4").worst;
    assert_eq!(
        (wire.instance.as_str(), wire.instance_net.as_str()),
        ("", "")
    );
    let (_, problems) = judged_fixture("chain", GF180, CHAIN, "logic", &[], &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("unchecked names electromigration ('logic')"));
    let (_, problems) = judged_fixture("chain", GF180, CHAIN, "", &[("vdd", "m1", 2.0)], &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("known_violations lists vdd: m1, whose worst wire"));
}

/// Every wire and cut over its limit counts against the parent, wherever it
/// lies, as the parent's test has no figure of the child's own: the parent
/// lists it. The report names the instance that holds it, and marks it for
/// a reader where the child's own target lists its net and layer too, not
/// where the instance is the child at other parameters, which the readings
/// name no child (check_test.py's case of the chain's readings).
#[test]
fn a_shortfall_in_a_childs_cell_is_the_parents() {
    let (report, problems) = judged_fixture("chain_over", GF180, CHAIN, "", &[], &[]);
    let m1 = layer_of(&report, "vdd", "m1");
    let worst = &m1.over[0];
    assert!(
        ["X1", "X2"].contains(&worst.instance.as_str()),
        "{}",
        worst.instance
    );
    assert_eq!(
        (worst.instance_net.as_str(), worst.inner.as_str()),
        ("vdd", "")
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("vdd: m1 is over its limit"))
    );
    // A cut array that a stage's cell draws is the stage's; the chain's own
    // via3 where its m4 lands, the chain's.
    let via1 = &layer_of(&report, "vdd", "via1").over[0];
    assert!(
        ["X1", "X2"].contains(&via1.instance.as_str()),
        "{}",
        via1.instance
    );
    assert_eq!(layer_of(&report, "vdd", "via3").worst.instance, "");
    let ratio = m1.worst.ratio;
    let listed: [(&str, &[(&str, &str)]); 1] = [(INVERTER, &[("vdd", "m1")])];
    let (report, problems) = judged_fixture("chain_over_stage", GF180, CHAIN, "", &[], &listed);
    let inner = |report: &Report| -> BTreeSet<String> {
        (layer_of(report, "vdd", "m1").over.iter())
            .map(|w| w.inner.clone())
            .collect()
    };
    assert_eq!(inner(&report), BTreeSet::from(["//t:inverter".to_string()]));
    assert!(
        problems
            .iter()
            .any(|p| p.contains("vdd: m1 is over its limit"))
    );
    assert!(
        summary(&report)
            .contains("some in children's cells whose targets list them too: //t:inverter")
    );
    // The parent lists it.
    let own = [("vdd", "m1", ratio * 1.01)];
    let (_, problems) = judged_fixture("chain_over_stage", GF180, CHAIN, "", &own, &listed);
    assert!(
        problems.iter().all(|p| !p.contains("vdd: m1")),
        "{problems:?}"
    );
    let (report, _) = judged_fixture("chain_over", GF180, CHAIN, "", &[], &listed);
    assert_eq!(inner(&report), BTreeSet::from([String::new()]));
}

/// A descriptor that gives no limits fails the check, naming the PDK,
/// rather than leaving its blocks unchecked; a target that opts out stays
/// unchecked, for its own reason.
#[test]
fn a_pdk_without_limits() {
    let (report, problems) = judged_fixture("bare", GF180, INVERTER, "", &[], &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains(
        "//t:inverter on gf180mcuD: gf180mcuD's descriptor gives no electromigration limits"
    ));
    assert_eq!(report.error, problems[0]);
    assert_eq!(report.unchecked, "");
    let (report, problems) = judged_fixture("bare_idle", GF180, INVERTER, "logic", &[], &[]);
    assert_eq!((report.unchecked.as_str(), problems.len()), ("logic", 0));
}

/// sky130A's limits are tabulated at 90 °C alone, so a use at 125 °C
/// fails, never extrapolated.
#[test]
fn a_use_hotter_than_every_column() {
    let (_, problems) = judged_fixture("inverter", "sky130A", INVERTER, "", &[], &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains(
        "no source covers sky130A at 125 °C: its electromigration limits are tabulated at 90 °C"
    ));
}

/// Current into a piece of metal that no pin leads out of, vdd's without
/// its pins, fails the test at each condition, and is the report's error, a
/// line each, beside what it measured.
#[test]
fn current_with_no_way_out() {
    let (report, problems) = judged_fixture("no_way_out", GF180, INVERTER, "", &[], &[]);
    // Five MOSFET corners, each with five passive corners, at three
    // supplies.
    assert_eq!(problems.len(), 75);
    let lines: Vec<String> = splitlines(&report.error)
        .iter()
        .map(|l| l.to_string())
        .collect();
    assert_eq!(lines, problems);
    assert_eq!(
        problems[0],
        "midway at tt, 125 °C, vdd 2.97 V: -100 uA enters a piece of vdd's metal that no pin \
         leads out of"
    );
    assert!(report.nets.iter().any(|n| n.net == "vss"));
    assert!(summary(&report).contains("  Current with no way out as drawn:\n    midway at tt"));
}

/// The use's lifetime, its conditions and DC states, its temperature above
/// every column's, and none at all.
#[test]
fn the_uses_lifetime() {
    let (report, problems) = judged_fixture("inverter", GF180, INVERTER, "", &[], &[]);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(
        report.conditions,
        "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
    );
    assert_eq!(report.states, ["midway"]);
    let (_, problems) = judged_fixture("hot", GF180, INVERTER, "", &[], &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("no source covers gf180mcuD at 130 °C"));
    let (report, problems) = judged_fixture("no_lifetime", GF180, INVERTER, "", &[], &[]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("//t:inverter on gf180mcuD: its requirements don't set lifetime"));
    // Nothing measured: the error alone.
    assert_eq!(
        summary(&report),
        format!(
            "Electromigration of {} on gf180mcuD: not measured: {}",
            report.cell, problems[0]
        )
    );
}

/// How far below its net's largest ratio a layer's worst carries only the
/// solve's rounding, and so ties at every condition: the measuring's
/// `NOISE` (worst.rs, ties.py), which the judge's tests don't link.
const NOISE: f64 = 1e-7;

/// Every corner at the use's supplies passes (the fixture `corners`, whose
/// conditions check_test.py holds to those that the program asks for); and
/// each layer that carries vdd's current names, as judged, the condition
/// that puts the most through it, the highest supply and, of the passive
/// corners that put the most, ll, which comes first; m2, which carries
/// only the solve's rounding, ties at every condition, and names the first.
#[test]
fn every_corner_at_the_uses_supplies_passes() {
    let (report, problems) = judged_fixture("corners", GF180, INVERTER, "", &[], &[]);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(
        report.conditions,
        "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 85 °C, vdd 2.64 and 3.96 V"
    );
    assert_eq!(report.limits_c, 85.0);
    let vdd = &report
        .nets
        .iter()
        .find(|n| n.net == "vdd")
        .expect("vdd")
        .layers;
    let largest = vdd.iter().map(|m| m.worst.ratio).fold(f64::MIN, f64::max);
    for measured in vdd {
        let carries = measured.worst.ratio > NOISE * largest;
        assert_eq!(carries, measured.layer != "m2", "{}", measured.layer);
        let expected = if carries {
            "tt, passives ll, 85 °C, vdd 3.96 V"
        } else {
            "tt, 85 °C, vdd 2.64 V"
        };
        assert_eq!(measured.worst.condition, expected, "{}", measured.layer);
    }
}

/// A spec that declares DC states and refuses activities, one that
/// declares activities and refuses DC states, and one that refuses both:
/// the report, as judged, says what each declares and why it declares none
/// of the other, and nothing of steering.
#[test]
fn the_report_says_what_the_spec_declares_and_refuses() {
    for (case, declared, no_operating_point, no_activity) in [
        (
            "inverter",
            vec!["the DC state midway"],
            "",
            "the inverter held midway, biased at DC",
        ),
        (
            "logic",
            vec!["the activity cycling"],
            "CMOS logic: no current at rest but leakage",
            "",
        ),
        (
            "idle",
            vec![],
            "CMOS logic: no current at rest but leakage",
            "a fixture whose input nothing drives",
        ),
    ] {
        let (report, _) = judged_fixture(case, GF180, INVERTER, "", &[], &[]);
        assert_eq!(report.declared, declared, "{case}");
        assert_eq!(
            (
                report.no_operating_point.as_str(),
                report.no_activity.as_str()
            ),
            (no_operating_point, no_activity),
            "{case}"
        );
        assert_eq!(report.steering, "", "{case}");
    }
}

/// A block whose schematic has a differential pair at its inputs declares a
/// hook that holds each above the other, or says why its use doesn't: the
/// test fails on what the program says of it alone, whatever its action
/// measured, unless the target opts out, where the check reads nothing; and
/// where nothing was measured and nothing kept it, the test says so.
#[test]
fn the_test_fails_on_its_steering_whatever_was_measured() {
    let steering = "//t:inv's spec says no_steering='a follower of a DC level', but its \
                    schematic has no differential pair at its inputs, two input ports that its \
                    symmetric or mirrored pairs map to each other, on the gates of a \
                    source-coupled pair: remove it from the spec's class statement";
    let mut measured = Report {
        cell: "inv".to_string(),
        pdk: GF180.to_string(),
        states: vec!["midway".to_string()],
        error: "no way out".to_string(),
        declared: vec!["the DC state balanced".to_string()],
        steering: steering.to_string(),
        ..Default::default()
    };
    let problems = judge(&mut measured, b"//t:inv", b"", &[], &[], &mut Vec::new());
    assert_eq!(said(&problems.expect("judged")), [steering]);
    let mut unchecked = Report {
        cell: "pair".to_string(),
        pdk: GF180.to_string(),
        unchecked: "its spec declares neither".to_string(),
        ..Default::default()
    };
    let problems = judge(
        &mut unchecked,
        b"//t:pair",
        b"logic",
        &[],
        &[],
        &mut Vec::new(),
    );
    assert_eq!(problems, Ok(Vec::new()));
    assert_eq!(unchecked.unchecked, "logic");
    let mut bare = Report {
        cell: "inv".to_string(),
        pdk: GF180.to_string(),
        declared: vec!["the DC state midway".to_string()],
        ..Default::default()
    };
    let problems = judge(&mut bare, b"//t:inv", b"", &[], &[], &mut Vec::new());
    assert_eq!(
        said(&problems.expect("judged")),
        ["the check measured nothing of inv"]
    );
}

/// A steered DC state's split, as the check's crate gives it of the pair at
/// the most even of its conditions (electromigration_fixtures_test.rs's
/// `how_the_pair_splits_its_current`), in the summary, for people.
#[test]
fn how_the_pair_splits_its_current() {
    let split = SteeredSplit {
        state: "high_inp".to_string(),
        input: "inp".to_string(),
        image: "inn".to_string(),
        input_devices: vec!["M1".to_string()],
        image_devices: vec!["M2".to_string()],
        input_share: 0.95,
        condition: "ss".to_string(),
        amperes: 100e-6,
        ..Default::default()
    };
    let report = Report {
        cell: "pair".to_string(),
        pdk: GF180.to_string(),
        states: vec!["high_inp".to_string()],
        steered: vec![split],
        ..Default::default()
    };
    assert!(summary(&report).contains(
        "  high_inp holds inp above inn: the pair's drains split 95.0 % (M1, on inp) to 5.0 % \
         (M2, on inn) at its most even, 0.1 mA in all, at ss"
    ));
}

/// Two listed layers in their order, the second's why a lone surrogate: the
/// first stays marked, the second neither known nor pinned
/// (report_test.py's `test_a_refused_mark_leaves_those_before_it`).
#[test]
fn a_refused_mark_leaves_those_before_it() {
    let mut found = Report {
        cell: "inv".into(),
        pdk: GF180.into(),
        states: vec!["on".into()],
        declared: vec!["on".into()],
        nets: vec![NetCurrent {
            net: "vdd".into(),
            amperes: 1e-3,
            layers: vec![
                layer("m1", "", wire(2.0, 1.0), vec![wire(2.0, 1.0)]),
                layer("m2", "", wire(2.0, 1.0), vec![wire(2.0, 1.0)]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let listed = [
        (
            (b"vdd".to_vec(), b"m2".to_vec()),
            Known {
                at_most: 2.5,
                why: b"\xed\xa0\x80".to_vec(),
            },
        ),
        (
            (b"vdd".to_vec(), b"m1".to_vec()),
            Known {
                at_most: 2.5,
                why: b"first".to_vec(),
            },
        ),
    ];
    assert_eq!(
        known_problems(&mut found, &listed, &mut Vec::new()),
        Err(Refusal::Unencodable)
    );
    let m1 = &found.nets[0].layers[0];
    let m2 = &found.nets[0].layers[1];
    assert!(m1.at_most.is_finite() && m2.at_most.is_finite());
    assert_eq!((m1.known.as_str(), m1.at_most), ("first", 2.5));
    assert_eq!((m2.known.as_str(), m2.at_most), ("", 0.0));
}

/// The target's own figure 0 at zero current (boundary `0.0 > 0.0` false, so
/// the worst's limit is set to 0 before the ratio's division by zero), at 0.5
/// mA (copied first, leaving limit unchanged), and a tighter figure 0.25 mA
/// putting the worst over (report_test.py's
/// `test_a_figure_of_zero_raises_after_the_worsts_limit`).
#[test]
fn a_figure_of_zero_at_zero_current_and_a_tighter_figure() {
    let contact_report = |value_ma: f64| Report {
        cell: "inv".into(),
        pdk: GF180.into(),
        states: vec!["on".into()],
        declared: vec!["on".into()],
        nets: vec![NetCurrent {
            net: "vdd".into(),
            amperes: 1e-3,
            layers: vec![layer(
                "contact",
                "licon",
                WireCurrent {
                    value_ma,
                    limit_ma: 1.0,
                    ratio: 0.5,
                    ..Default::default()
                },
                Vec::new(),
            )],
            ..Default::default()
        }],
        estimated: vec![EstimatedFigure {
            estimate: "licon".into(),
            figure: "125 °C: contact".into(),
            held: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let zero = taken(&[], &[("licon", 0.0)]);
    for (value_ma, expected_limit) in [(0.0, 0.0), (0.5, 1.0)] {
        let mut found = contact_report(value_ma);
        assert_eq!(
            as_taken(&mut found, &zero, &mut Vec::new()),
            Err(Refusal::DivisionByZero)
        );
        let contact = &found.nets[0].layers[0];
        assert_eq!(
            (contact.worst.limit_ma, contact.worst.ratio),
            (expected_limit, 0.5)
        );
    }
    let mut held = contact_report(0.5);
    assert_eq!(
        as_taken(&mut held, &taken(&[], &[("licon", 0.25)]), &mut Vec::new()),
        Ok(Vec::new())
    );
    let contact = &held.nets[0].layers[0];
    assert!(contact.worst.limit_ma.is_finite() && contact.worst.ratio.is_finite());
    assert_eq!((contact.worst.limit_ma, contact.worst.ratio), (0.25, 2.0));
    assert_eq!(
        contact.over.iter().map(|w| w.ratio).collect::<Vec<_>>(),
        vec![2.0]
    );
}
