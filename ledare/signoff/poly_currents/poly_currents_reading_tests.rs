// Tests of the crate `poly_currents_reading`: the marks that it makes on a
// report, which a caller in Rust reads, as the events that the binding gave
// the Python replayed them; its refusals as Python's. poly_currents_reading_test.py
// and the parity probe held its words to the Python's, until 16i-15j deleted
// the test and the binding.

use super::*;

/// The text of a str's code points, as the tests replay a mark.
fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
use estimated_figure_rust_proto::ledare::EstimatedFigure;

fn run(ma_per_um: f64, narrowest: f64, drop: f64) -> Run {
    Run {
        ma: ma_per_um * narrowest,
        ma_per_um,
        width_um: narrowest,
        narrowest_um: narrowest,
        x_um: 1.0,
        y_um: 2.0,
        state: "on".to_string(),
        condition: "tt".to_string(),
        resistances: "typical".to_string(),
        exit: "out".to_string(),
        drop_mv: drop,
        drop_state: "on".to_string(),
        drop_condition: "tt".to_string(),
        drop_resistances: "high".to_string(),
        ..Default::default()
    }
}

fn net(item: &str, runs: Vec<Run>) -> Net {
    Net {
        item: item.to_string(),
        runs,
        limit: 1.0,
        ..Default::default()
    }
}

/// A report of two nets: vdd's runs over and under the figure, ties among
/// them, and y's one run.
fn report() -> Report {
    let mut judged = run(1.5, 0.2, 2.0);
    judged.judged_ma_per_um = Some(3.0);
    judged.judged_drop_mv = Some(0.1);
    Report {
        cell: "inv".to_string(),
        pdk: "gf180mcuD".to_string(),
        declared: vec!["on".to_string()],
        states: vec!["on".to_string()],
        least_um: 0.18,
        drop_limit_mv: 1.0,
        poly_shapes: 3,
        nets: vec![
            net(
                "vdd",
                vec![
                    run(0.5, 0.18, 0.5),
                    judged,
                    run(2.0, 0.36, 2.0),
                    run(2.0, 0.36, 2.0),
                ],
            ),
            net("y", vec![run(0.1, 0.18, 3.0)]),
        ],
        estimated: vec![
            EstimatedFigure {
                estimate: "poly".to_string(),
                field: "current".to_string(),
                held: 2,
                ..Default::default()
            },
            EstimatedFigure {
                estimate: "drop".to_string(),
                field: DROP_FIELD.to_string(),
                held: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// `events` made on `report`, as poly_currents_reading.py's `_mark` makes
/// them on its message.
fn replayed(report: &mut Report, events: &[Event]) {
    for event in events {
        match event {
            Event::Unchecked(why) => report.unchecked = lossy(why),
            Event::Dropped => report.nets.clear(),
            Event::DropLimit(drop_mv) => report.drop_limit_mv = *drop_mv,
            Event::Limit { net, limit } => report.nets[*net].limit = *limit,
            Event::Run {
                net,
                run,
                ratio,
                critical,
                over,
            } => {
                let run = &mut report.nets[*net].runs[*run];
                run.ratio = *ratio;
                if let Some(critical) = critical {
                    run.critical = *critical;
                }
                run.over = *over;
            }
            Event::Ordered {
                net,
                order,
                ratio,
                over,
            } => {
                let net = &mut report.nets[*net];
                net.runs = order.iter().map(|&k| net.runs[k].clone()).collect();
                net.ratio = *ratio;
                net.over = *over;
            }
            Event::Known { net, why, at_most } => {
                let net = &mut report.nets[*net];
                net.known = lossy(why);
                if let Some(at_most) = at_most {
                    net.at_most = *at_most;
                }
            }
        }
    }
}

fn taken(declined: &[&str], figures: &[(&str, f64)]) -> Taken {
    let mut taken = Taken::default();
    for name in declined {
        taken.declined.set(name.as_bytes(), b"why".to_vec());
    }
    for (name, figure) in figures {
        taken.overridden.set(name.as_bytes(), b"its own".to_vec());
        let mut given = Dict::new();
        given.set(b"", *figure);
        taken.figures.set(name.as_bytes(), given);
    }
    taken
}

fn known(entries: &[(&str, Option<f64>)]) -> Vec<(Bytes, pool_reading::Listed)> {
    entries
        .iter()
        .map(|(name, at_most)| {
            (
                name.as_bytes().to_vec(),
                pool_reading::Listed {
                    why: b"why".to_vec(),
                    at_most: *at_most,
                },
            )
        })
        .collect()
}

#[test]
fn the_report_is_marked_as_its_events_mark_it() {
    // Each mark that the verdict makes on the report here, which the
    // sign-off table's Rust reads, is the mark that its event makes on a
    // copy, as poly_currents_reading.py replays them on its message: of
    // each check, the nets held to the target's own figures, their runs in
    // a new order, and each listed net's entry; and the nets dropped of a
    // decline.
    for (check, declined, figures) in [
        (CHECK, vec![], vec![("poly", 0.75)]),
        (NARROW, vec![], vec![("poly", 2.0), ("drop", 0.4)]),
        (CHECK, vec!["drop"], vec![]),
    ] {
        let mut marked = report();
        let mut events = Vec::new();
        let listed = known(&[("vdd", Some(3.0)), ("y", None), ("z", Some(1.0))]);
        let verdict = judge(
            &mut marked,
            b"//t:inv",
            b"",
            &listed,
            check.as_bytes(),
            &taken(&declined, &figures),
            &mut events,
        )
        .expect("judged");
        let mut copy = report();
        replayed(&mut copy, &events);
        assert_eq!(marked, copy, "{check} {declined:?} {figures:?}");
        assert!(!events.is_empty());
        assert!(!verdict.is_empty(), "{check}");
    }
}

#[test]
fn the_runs_are_ordered_worst_first() {
    // Of the current, the over first, each from the worst down, the first
    // of tied ones in the report's order first; of the narrow poly, the
    // critical first, then the worst.
    let mut held = report();
    let mut events = Vec::new();
    as_taken(
        &mut held,
        &taken(&[], &[("poly", 0.75)]),
        CHECK.as_bytes(),
        &mut events,
    )
    .expect("taken");
    let ratios: Vec<f64> = held.nets[0].runs.iter().map(|r| r.ratio).collect();
    assert_eq!(ratios, vec![4.0, 2.0 / 0.75, 2.0 / 0.75, 0.5 / 0.75]);
    assert_eq!(held.nets[0].runs[1].narrowest_um, 0.36);
    assert!(held.nets[0].over);
    let mut narrow = report();
    as_taken(
        &mut narrow,
        &taken(&[], &[("poly", 2.0)]),
        NARROW.as_bytes(),
        &mut events,
    )
    .expect("taken");
    let runs = &narrow.nets[0].runs;
    assert!(runs[0].critical && runs[1].critical && !runs[2].critical);
    assert!(runs[0].ratio >= runs[1].ratio);
    assert_eq!(narrow.nets[0].ratio, runs[0].ratio);
}

#[test]
fn a_run_of_no_width_raises_after_the_marks_before_it() {
    // As Python's float division raised it: the net's limit and its runs
    // before it marked.
    let mut zero = report();
    zero.nets[0].runs[1].narrowest_um = -0.0;
    let mut events = Vec::new();
    assert_eq!(
        as_taken(
            &mut zero,
            &taken(&[], &[("poly", 2.0)]),
            NARROW.as_bytes(),
            &mut events
        ),
        Err(Raised::ZeroDivision)
    );
    assert!(matches!(
        events[..],
        [
            Event::DropLimit(_),
            Event::Limit { net: 0, limit },
            Event::Run { net: 0, run: 0, .. }
        ] if limit == 0.36
    ));
    assert!(zero.nets[0].limit.is_finite());
    assert_eq!(zero.nets[0].limit, 0.36);
    let mut copy = report();
    copy.nets[0].runs[1].narrowest_um = -0.0;
    replayed(&mut copy, &events);
    assert_eq!(zero, copy);
}

#[test]
fn a_check_of_no_name_and_a_net_of_no_runs_are_refused_as_pythons() {
    let mut events = Vec::new();
    assert_eq!(
        as_taken(&mut report(), &Taken::default(), b"x", &mut events),
        Err(Raised::Key(b"x".to_vec()))
    );
    assert_eq!(summary(&report(), b"x"), Err(Raised::Key(b"x".to_vec())));
    // Known nets are marked before a missing net's words name the check.
    let mut marked = report();
    let found = known_problems(
        &mut marked,
        &known(&[("a", None), ("vdd", Some(1.0))]),
        b"x",
        &mut events,
    );
    assert_eq!(found, Err(Raised::Key(b"x".to_vec())));
    let mut empty = report();
    empty.nets[1].runs.clear();
    empty.nets[1].over = true;
    assert_eq!(summary(&empty, CHECK.as_bytes()), Err(Raised::Index));
    assert_eq!(
        known_problems(&mut empty, &[], CHECK.as_bytes(), &mut events),
        Err(Raised::Index)
    );
}

#[test]
fn ties_are_ordered_as_pythons() {
    // ties.py's `ordered`: the largest first, the first by position of
    // those tied with it; within the noise, all tied.
    let value = [1.0, 2.0, 2.0 + 1e-7, 3.0, 1e-9, 2e-9];
    assert_eq!(
        ordered(&[0, 1, 2, 3, 4, 5], &value, 3e-7),
        vec![3, 1, 2, 0, 4, 5]
    );
    assert!(tied(1.0, 1.0 + 1e-7, 0.0));
    assert!(!tied(1.0, 1.0 + 1e-5, 0.0));
    assert!(tied(f64::INFINITY, f64::INFINITY, 0.0));
    assert!(!tied(f64::NAN, f64::NAN, 1.0));
    assert!(most([f64::NAN, 1.0], 0.0).is_nan());
    assert_eq!(most([1.0, f64::NAN, 2.0], 0.0), 2.0);
    assert_eq!(most([], 7.0), 7.0);
}

#[test]
fn the_summary_names_its_check() {
    let said = summary(&report(), NARROW.as_bytes()).expect("said");
    assert!(
        said.starts_with("Narrow poly of inv on gf180mcuD, held to "),
        "{said}"
    );
    assert!(said.contains("A run's drop is critical at 1 mV or more"));
    let mut blank = report();
    blank.states = vec![String::new()];
    let said = summary(&blank, CHECK.as_bytes()).expect("said");
    assert!(said.contains("At the DC states, none, as its spec declares none, at "));
}

#[test]
fn a_why_that_isnt_a_str_marks_nothing() {
    // A listed net's why, or an opt-out's, of a lone surrogate's code
    // points, which the Python's message refuses before anything changes:
    // the report here left as it was.
    let mut marked = report();
    let mut events = Vec::new();
    let mut listed = known(&[("vdd", Some(3.0))]);
    listed[0].1.why = b"\xed\xa0\x80".to_vec();
    assert_eq!(
        known_problems(&mut marked, &listed, CHECK.as_bytes(), &mut events),
        Err(Raised::Unencodable)
    );
    assert_eq!(marked, report());
    assert!(matches!(events[..], [Event::Known { net: 0, .. }]));
    let mut opted = report();
    opted.declared.clear();
    assert_eq!(
        judge(
            &mut opted,
            b"//t:inv",
            b"\xed\xa0\x80",
            &[],
            CHECK.as_bytes(),
            &Taken::default(),
            &mut Vec::new()
        ),
        Err(Raised::Unencodable)
    );
    assert_eq!(opted.unchecked, "");
}

/// `report`'s first net's runs, of these currents per um, one under the
/// other, each at its own place.
fn currents(report: &mut Report, ma_per_um: &[f64]) {
    report.nets[0].runs = ma_per_um
        .iter()
        .enumerate()
        .map(|(k, &ma)| {
            let mut found = run(ma, 0.18, 2.0);
            found.x_um = k as f64;
            found
        })
        .collect();
}

fn places(report: &Report) -> Vec<f64> {
    report.nets[0].runs.iter().map(|r| r.x_um).collect()
}

#[test]
fn what_an_estimate_held_is_true_of_any_sign() {
    let mut held = report();
    held.estimated[0].held = -1;
    let mut events = Vec::new();
    let problems = as_taken(
        &mut held,
        &taken(&[], &[("poly", 0.75)]),
        CHECK.as_bytes(),
        &mut events,
    )
    .expect("taken");
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn an_estimates_own_figure_is_its_first_nets_and_the_least_widths() {
    // Of the current, the first net's limit; of the narrow poly, a
    // multiple of the least width, a negative one as it is, none of 0 as 1.
    let own = |report: &mut Report, check: &str, figure: f64| {
        as_taken(
            report,
            &taken(&[], &[("poly", figure)]),
            check.as_bytes(),
            &mut Vec::new(),
        )
        .expect("taken")
        .iter()
        .any(|p| p.starts_with(b"the target gives poly's own figure"))
    };
    let mut two = report();
    two.nets[1].limit = 5.0;
    assert!(own(&mut two.clone(), CHECK, 1.0));
    assert!(!own(&mut two, CHECK, 5.0));
    let mut negative = report();
    negative.least_um = -0.18;
    assert!(own(&mut negative, NARROW, 1.0 / -0.18));
    let mut none = report();
    none.least_um = 0.0;
    assert!(own(&mut none.clone(), NARROW, 1.0));
    // Held to the figure times the least width, 0, as it is.
    as_taken(
        &mut none,
        &taken(&[], &[("poly", 2.0)]),
        NARROW.as_bytes(),
        &mut Vec::new(),
    )
    .expect("taken");
    assert_eq!(none.nets[0].limit, 0.0);
}

#[test]
fn a_problem_is_said_once() {
    let mut twice = report();
    twice.estimated.push(twice.estimated[0].clone());
    let problems = as_taken(
        &mut twice,
        &taken(&[], &[("poly", 1.0)]),
        CHECK.as_bytes(),
        &mut Vec::new(),
    )
    .expect("taken");
    assert_eq!(problems.len(), 1, "{problems:?}");
}

#[test]
fn a_drop_at_its_figure_is_critical() {
    let mut at = report();
    at.nets[0].runs = vec![run(1.0, 0.18, 1.0 * (1.0 - EXACT))];
    rated(&mut at, true, 0.36, 1.0, &mut Vec::new()).expect("rated");
    assert!(at.nets[0].runs[0].critical);
}

#[test]
fn a_current_within_its_tolerance_of_its_figure_isnt_over() {
    let mut within = report();
    currents(&mut within, &[1.0 + 5e-7]);
    rated(&mut within, false, 1.0, 1.0, &mut Vec::new()).expect("rated");
    assert!(!within.nets[0].runs[0].over);
}

#[test]
fn the_runs_are_ordered_as_pythons() {
    // Of the narrow poly, the critical from the worst down; of the current,
    // with a NaN, by Python's sort of the ratios from the worst down; and
    // within the noise of the net's worst, tied, by place.
    let mut narrow = report();
    narrow.nets[0].runs = (0..3)
        .map(|k| {
            let mut found = run(1.0, [0.36, 0.18, 0.27][k], 2.0);
            found.x_um = k as f64;
            found
        })
        .collect();
    rated(&mut narrow, true, 0.36, 1.0, &mut Vec::new()).expect("rated");
    assert_eq!(places(&narrow), vec![1.0, 2.0, 0.0]);
    let mut nan = report();
    currents(&mut nan, &[1.0, 3.0, f64::NAN]);
    rated(&mut nan, false, 10.0, 1.0, &mut Vec::new()).expect("rated");
    assert_eq!(places(&nan), vec![1.0, 0.0, 2.0]);
    let mut noise = report();
    currents(&mut noise, &[1.0, 1e-9, 2e-9]);
    rated(&mut noise, false, 10.0, 1.0, &mut Vec::new()).expect("rated");
    assert_eq!(places(&noise), vec![0.0, 1.0, 2.0]);
}

#[test]
fn an_entry_reads_the_last_net_of_its_item() {
    let mut twice = report();
    twice.nets[1].item = "vdd".to_string();
    let mut events = Vec::new();
    known_problems(
        &mut twice,
        &known(&[("vdd", Some(9.0))]),
        CHECK.as_bytes(),
        &mut events,
    )
    .expect("judged");
    assert!(matches!(events[..], [Event::Known { net: 1, .. }]));
}

#[test]
fn a_pin_of_none_or_zero_is_zero() {
    // `at_most or 0.0`: -0.0 as 0.0; and a net over its figure with no pin
    // is more than the 0 that it accepts.
    let mut over = report();
    over.nets[0].over = true;
    over.nets[0].ratio = 2.0;
    let mut events = Vec::new();
    let problems = known_problems(
        &mut over,
        &known(&[("vdd", None), ("y", Some(-0.0))]),
        CHECK.as_bytes(),
        &mut events,
    )
    .expect("judged");
    assert_eq!(over.nets[1].at_most.to_bits(), 0.0_f64.to_bits());
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with(b"vdd is 2 of its figure, more than the 0 that")),
        "{problems:?}"
    );
}

#[test]
fn the_opt_out_reads_the_poly_and_the_pdks_answer() {
    // A count of poly of any sign but 0 is poly; a PDK that answers the
    // hazard unchecked needs no opt-out of a spec that declares nothing;
    // and without poly, what the target takes is judged too.
    let judged = |report: &mut Report, taken: &Taken| {
        judge(
            report,
            b"//t:inv",
            b"",
            &known(&[("vdd", Some(9.0))]),
            CHECK.as_bytes(),
            taken,
            &mut Vec::new(),
        )
        .expect("judged")
    };
    let mut negative = report();
    negative.poly_shapes = -1;
    let problems = judged(&mut negative, &Taken::default());
    assert!(
        problems.iter().all(|p| !p.ends_with(b": remove it")),
        "{problems:?}"
    );
    let mut unanswered = report();
    unanswered.declared.clear();
    unanswered.unanswered = true;
    let problems = judged(&mut unanswered, &Taken::default());
    assert!(
        problems.iter().all(|p| !p.starts_with(b"//t:inv has")),
        "{problems:?}"
    );
    let mut none = report();
    none.poly_shapes = 0;
    let problems = judged(&mut none, &taken(&["nowhere"], &[]));
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with(b"the target declines nowhere")),
        "{problems:?}"
    );
}

#[test]
fn the_words_say_what_there_is() {
    // A run of no drop says none; no state, no run of current; and no net
    // over the figure, nets.
    let mut quiet = run(1.0, 0.18, 0.0);
    quiet.drop_state = String::new();
    assert!(!describe_run(&quiet).contains("; a drop of"));
    assert!(describe_run(&run(1.0, 0.18, 1.0)).contains("; a drop of 1000 uV"));
    let mut none = report();
    none.states.clear();
    none.nets.clear();
    let said = summary(&none, CHECK.as_bytes()).expect("said");
    assert!(
        !said.contains("No run of poly carries a DC current"),
        "{said}"
    );
    assert!(said.contains("  0 nets over the figure"), "{said}");
}

#[test]
fn a_critical_run_is_over_past_its_width_by_more_than_the_grid() {
    // Held to a width of 1 + 1e-9 times its own, a critical run is at it,
    // not over; a float above that is over, and one below it isn't (Sol's
    // review of !1369).
    let at = 1.0 + EXACT;
    for (limit, over) in [
        (at, false),
        (f64::from_bits(at.to_bits() + 1), true),
        (f64::from_bits(at.to_bits() - 1), false),
    ] {
        let mut held = report();
        held.nets[0].runs = vec![run(1.0, 1.0, 2.0)];
        rated(&mut held, true, limit, 1.0, &mut Vec::new()).expect("rated");
        assert!(held.nets[0].runs[0].critical);
        assert_eq!(held.nets[0].runs[0].over, over, "{limit}");
    }
}

const ESTIMATE: &str = "estimated_narrow_poly";
const DROP: &str = "estimated_narrow_poly_drop";
const CURRENT: &str = "estimated_poly_currents";

/// A report of `nets`, narrow poly's, at 1 mV and twice 0.18 um, by Ledare's
/// estimates of both where `estimated` (poly_currents_reading_test.py's
/// `_report`).
fn poly_report(nets: Vec<Net>, estimated: bool) -> Report {
    let held = nets.len() as i32;
    Report {
        cell: "t".into(),
        pdk: "gf180mcuD".into(),
        poly_shapes: 4,
        declared: vec!["the DC state biased".into()],
        source: "s".into(),
        states: vec!["biased".into()],
        least_um: 0.18,
        drop_limit_mv: 1.0,
        nets,
        estimated: if estimated {
            vec![
                EstimatedFigure {
                    hazard: NARROW.into(),
                    field: "figure".into(),
                    estimate: ESTIMATE.into(),
                    held,
                    ..Default::default()
                },
                EstimatedFigure {
                    hazard: NARROW.into(),
                    field: DROP_FIELD.into(),
                    estimate: DROP.into(),
                    held,
                    ..Default::default()
                },
            ]
        } else {
            Vec::new()
        },
        ..Default::default()
    }
}

fn poly_net(item: &str, ratio: f64, over: bool) -> Net {
    Net {
        item: item.into(),
        runs: vec![Run {
            ma: 0.1,
            ma_per_um: 0.5,
            width_um: 0.2,
            narrowest_um: 0.2,
            ratio,
            over,
            ..Default::default()
        }],
        limit: 1.0,
        ratio,
        over,
        ..Default::default()
    }
}

fn narrow_net(item: &str, narrowest_um: f64, drop_mv: f64) -> Net {
    let ratio = 0.36 / narrowest_um;
    let critical = drop_mv >= 1.0;
    let over = critical && ratio > 1.0;
    Net {
        item: item.into(),
        runs: vec![Run {
            ma: 0.1,
            ma_per_um: 0.5,
            width_um: narrowest_um,
            narrowest_um,
            drop_mv,
            critical,
            ratio,
            over,
            ..Default::default()
        }],
        limit: 0.36,
        ratio: if critical { ratio } else { 0.0 },
        over,
        ..Default::default()
    }
}

fn poly_entry(why: &str, at_most: Option<f64>) -> pool_reading::Listed {
    pool_reading::Listed {
        why: why.as_bytes().to_vec(),
        at_most,
    }
}

fn words(verdict: Vec<Bytes>) -> Vec<String> {
    verdict
        .into_iter()
        .map(|w| String::from_utf8(w).unwrap())
        .collect()
}

#[test]
fn a_net_over_its_figure_fails_unless_listed() {
    let mut found = poly_report(
        vec![poly_net("vdd", 1.5, true), poly_net("vss", 0.3, false)],
        false,
    );
    let problems = judge(
        &mut found,
        b"//t",
        b"",
        &[],
        CHECK.as_bytes(),
        &Taken::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(problems),
        [
            "vdd's poly is over its figure, which known_violations doesn't list on gf180mcuD: \
             vdd, 1.5 of 1000 uA/um: 500 uA/um (100 uA across 0.2 um, 0.2 um at its narrowest) \
             at (0, 0) um;  at ,  resistances, "
        ]
    );
    let mut listed = poly_report(vec![poly_net("vdd", 1.5, true)], false);
    let problems = judge(
        &mut listed,
        b"//t",
        b"",
        &[(b"vdd".to_vec(), poly_entry("w", Some(1.6)))],
        CHECK.as_bytes(),
        &Taken::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(problems, Vec::<Bytes>::new());
    assert_eq!(listed.nets[0].known, "w");
    assert!(listed.nets[0].at_most.is_finite());
    assert_eq!(listed.nets[0].at_most, 1.6);
    let mut tight = poly_report(vec![poly_net("vdd", 1.5, true)], false);
    let more = judge(
        &mut tight,
        b"//t",
        b"",
        &[(b"vdd".to_vec(), poly_entry("w", Some(1.2)))],
        CHECK.as_bytes(),
        &Taken::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(more),
        [
            "vdd is 1.5 of its figure, more than the 1.2 that known_violations accepts: vdd, 1.5 \
             of 1000 uA/um: 500 uA/um (100 uA across 0.2 um, 0.2 um at its narrowest) at (0, 0) \
             um;  at ,  resistances, "
        ]
    );
}

#[test]
fn the_judged_figures_are_what_a_blocks_own_figure_holds() {
    let cases = [
        (
            false,
            Run {
                ma_per_um: 0.5,
                judged_ma_per_um: Some(0.9),
                narrowest_um: 1.0,
                ..Default::default()
            },
            0.8,
            (0.9, 0.0),
        ),
        (
            true,
            Run {
                ma_per_um: 0.1,
                drop_mv: 0.9999998,
                judged_drop_mv: Some(1.0000002),
                narrowest_um: 0.1,
                ..Default::default()
            },
            1.0,
            (0.1, 1.0000002),
        ),
    ];
    for (narrow, found_run, figure, expected) in cases {
        let (ma, drop) = judged_of(&found_run);
        assert!(ma.is_finite() && drop.is_finite());
        assert_eq!((ma, drop), expected);
        let mut found = Report {
            nets: vec![Net {
                item: "vdd".into(),
                runs: vec![found_run],
                ..Default::default()
            }],
            ..Default::default()
        };
        rated(
            &mut found,
            narrow,
            if narrow { 0.18 } else { figure },
            figure,
            &mut Vec::new(),
        )
        .unwrap();
        assert!(found.nets[0].over, "narrow={narrow}");
    }
    let mut tied = Report {
        nets: vec![Net {
            item: "vdd".into(),
            runs: vec![
                Run {
                    ma_per_um: 1.2,
                    x_um: 0.0,
                    ..Default::default()
                },
                Run {
                    ma_per_um: 1.2000003,
                    x_um: 1.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    rated(&mut tied, false, 0.99, 0.0, &mut Vec::new()).unwrap();
    assert_eq!(places(&tied), vec![0.0, 1.0]);
}

#[test]
fn a_run_of_nan_is_listed_as_base_listed_it() {
    for (ma_values, expected) in [
        (&[f64::NAN, 2.0][..], &[0.0, 1.0][..]),
        (&[0.5, f64::NAN, 2.0][..], &[0.0, 1.0, 2.0][..]),
        (&[2.0, f64::NAN, 0.5][..], &[0.0, 1.0, 2.0][..]),
    ] {
        let mut found = Report {
            nets: vec![Net {
                item: "vdd".into(),
                runs: ma_values
                    .iter()
                    .enumerate()
                    .map(|(x, &ma_per_um)| Run {
                        ma_per_um,
                        narrowest_um: 1.0,
                        x_um: x as f64,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        };
        rated(&mut found, false, 1.0, 0.0, &mut Vec::new()).unwrap();
        assert_eq!(places(&found), expected, "{ma_values:?}");
    }
}

#[test]
fn a_stale_entry_fails() {
    let mut within_report = poly_report(vec![poly_net("vdd", 0.3, false)], false);
    let within = judge(
        &mut within_report,
        b"//t",
        b"",
        &[(b"vdd".to_vec(), poly_entry("w", Some(1.2)))],
        CHECK.as_bytes(),
        &Taken::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(within),
        ["known_violations lists vdd, which is 0.3 of its figure: remove it from the list"]
    );
    let mut missing_report = poly_report(Vec::new(), false);
    let missing = judge(
        &mut missing_report,
        b"//t",
        b"",
        &[(b"vdd".to_vec(), poly_entry("w", Some(1.2)))],
        CHECK.as_bytes(),
        &Taken::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(missing),
        [
            "known_violations lists vdd, whose poly the poly current check doesn't measure a DC \
             current in, in t on gf180mcuD"
        ]
    );
}

#[test]
fn the_opt_out_and_an_error() {
    let mut found = poly_report(vec![poly_net("vdd", 0.3, false)], false);
    let problem = judge(
        &mut found,
        b"//t",
        b"why",
        &[],
        CHECK.as_bytes(),
        &Taken::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(problem),
        [
            "//t's unchecked names electromigration ('why'), which the poly_currents check \
             follows, but its spec declares the DC state biased, at which the poly_currents check \
             reads its poly's currents: remove it from its exceptions file, or, where the file's \
             other targets keep it, narrow its entry's `target` to them"
        ]
    );
    found.error = "e".into();
    let problem = judge(
        &mut found,
        b"//t",
        b"",
        &[],
        CHECK.as_bytes(),
        &Taken::default(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(words(problem), ["e"]);
}

#[test]
fn a_decline_of_either_estimate_drops_the_nets() {
    for estimate in [ESTIMATE, DROP] {
        let mut found = poly_report(vec![narrow_net("a", 0.18, 2.0)], true);
        let problems = judge(
            &mut found,
            b"//t",
            b"",
            &[],
            NARROW.as_bytes(),
            &taken(&[estimate], &[]),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(problems, Vec::<Bytes>::new(), "{estimate}");
        assert!(found.nets.is_empty(), "{estimate}");
    }
}

#[test]
fn an_override_of_the_width() {
    let mut found = poly_report(vec![narrow_net("a", 0.18, 2.0)], true);
    let problems = judge(
        &mut found,
        b"//t",
        b"",
        &[],
        NARROW.as_bytes(),
        &taken(&[], &[(ESTIMATE, 1.0)]),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(problems, Vec::<Bytes>::new());
    assert_eq!(found.nets.len(), 1);
    let net = &found.nets[0];
    assert!(net.limit.is_finite() && (net.limit - 0.18).abs() < 1e-12);
    assert!(net.ratio.is_finite() && (net.ratio - 1.0).abs() < 1e-12);
    assert!(!net.over);
    let mut same = poly_report(vec![narrow_net("a", 0.36, 2.0)], true);
    let problems = judge(
        &mut same,
        b"//t",
        b"",
        &[],
        NARROW.as_bytes(),
        &taken(&[], &[(ESTIMATE, 2.0)]),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(problems),
        [
            "the target gives estimated_narrow_poly's own figure, 2 times the least, on \
             gf180mcuD: a block overrides an estimate with a figure of its own, or takes it"
        ]
    );
}

#[test]
fn an_override_of_the_drop() {
    let mut found = poly_report(vec![narrow_net("a", 0.18, 2.0)], true);
    let problems = judge(
        &mut found,
        b"//t",
        b"",
        &[],
        NARROW.as_bytes(),
        &taken(&[], &[(DROP, 3.0)]),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(problems, Vec::<Bytes>::new());
    assert_eq!(found.nets.len(), 1);
    let net = &found.nets[0];
    assert!(found.drop_limit_mv.is_finite() && net.ratio.is_finite());
    assert_eq!(
        (found.drop_limit_mv, net.ratio, net.over),
        (3.0, 0.0, false)
    );
    let mut lower = poly_report(vec![narrow_net("a", 0.18, 0.8)], true);
    let problems = judge(
        &mut lower,
        b"//t",
        b"",
        &[],
        NARROW.as_bytes(),
        &taken(&[], &[(DROP, 0.5)]),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(problems),
        [
            "a's poly is over its figure, which known_violations doesn't list on gf180mcuD: a, 2: \
             0.18 um, narrower than 0.36 um: 500 uA/um (100 uA across 0.18 um, 0.18 um at its \
             narrowest) at (0, 0) um;  at ,  resistances, "
        ]
    );
}

#[test]
fn an_override_of_the_current() {
    let mut found = poly_report(vec![poly_net("vdd", 1.5, true)], false);
    found.drop_limit_mv = 0.0;
    found.estimated.push(EstimatedFigure {
        hazard: CHECK.into(),
        estimate: CURRENT.into(),
        held: 1,
        ..Default::default()
    });
    found.nets[0].runs[0].ma_per_um = 1.5;
    let problems = judge(
        &mut found,
        b"//t",
        b"",
        &[],
        CHECK.as_bytes(),
        &taken(&[], &[(CURRENT, 2.0)]),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(problems, Vec::<Bytes>::new());
    assert_eq!(found.nets.len(), 1);
    let net = &found.nets[0];
    assert!(net.ratio.is_finite() && (net.ratio - 0.75).abs() < 1e-12);
    assert!(!net.over);
}

#[test]
fn a_decline_of_what_nothing_rests_on_fails() {
    let mut found = poly_report(Vec::new(), true);
    let problems = judge(
        &mut found,
        b"//t",
        b"",
        &[],
        NARROW.as_bytes(),
        &taken(&[ESTIMATE], &[]),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(
        words(problems),
        [
            "the target declines estimated_narrow_poly on gf180mcuD, but the narrow poly check \
             held nothing in the block to it: remove it"
        ]
    );
}

#[test]
fn summary_what_the_report_says() {
    let mut found = poly_report(vec![narrow_net("a", 0.18, 2.0)], true);
    found.guideline = true;
    found.activities.push("cycling".into());
    found.activities_unchecked = "u".into();
    let text = summary(&found, NARROW.as_bytes()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "Narrow poly of t on gf180mcuD, held to s, a guideline",
            "  A run's drop is critical at 1 mV or more",
            "  Poly at 0 ohms a square, 0 high and 0 low",
            "  against  (: ), as ",
            "  against  (: ), as ",
            "  At the DC states, biased, at , each net's worst run of poly:",
            "    a, 2: 0.18 um, narrower than 0.36 um: 500 uA/um (100 uA across 0.18 um, 0.18 um \
             at its narrowest) at (0, 0) um;  at ,  resistances, ",
            "  1 net over the figure",
            "    a:",
            "      2: 500 uA/um (100 uA across 0.18 um, 0.18 um at its narrowest) at (0, 0) um;  \
             at ,  resistances, ",
            "  The activities cycling: unchecked: u",
        ]
    );
    let empty_text = summary(&poly_report(Vec::new(), false), CHECK.as_bytes()).unwrap();
    let empty_lines: Vec<&str> = empty_text.lines().collect();
    assert_eq!(
        empty_lines,
        [
            "Poly current of t on gf180mcuD, held to s",
            "  Poly at 0 ohms a square, 0 high and 0 low",
            "  At the DC states, biased, at ",
            "    No run of poly carries a DC current",
            "  0 nets over the figure",
        ]
    );
    let mut unchecked = poly_report(Vec::new(), false);
    unchecked.unchecked = "r".into();
    assert_eq!(
        summary(&unchecked, CHECK.as_bytes()).unwrap(),
        "Poly current of t on gf180mcuD: unchecked: r"
    );
}

#[test]
fn the_reltol_is_the_dc_states() {
    use buffa::Message;
    use python_constants_rust_proto::ledare::PythonConstants;
    let python = PythonConstants::decode_from_slice(&signoff_fixtures::bytes(
        "ledare/signoff/poly_currents",
        "python_constants.binpb",
    ))
    .expect("Python's constants decode");
    assert_eq!(STATIC_RELTOL.to_bits(), python.static_reltol.to_bits());
    assert_eq!(
        STATIC_RELTOL.to_bits(),
        voltages_reading::STATIC_RELTOL.to_bits()
    );
}

#[test]
fn a_refused_mark_leaves_those_before_it() {
    let mut found = poly_report(
        vec![poly_net("a", 2.0, true), poly_net("b", 2.0, true)],
        false,
    );
    let listed = [
        (
            b"b".to_vec(),
            pool_reading::Listed {
                why: b"\xed\xa0\x80".to_vec(),
                at_most: Some(3.0),
            },
        ),
        (b"a".to_vec(), poly_entry("first", Some(3.0))),
    ];
    let mut events = Vec::new();
    assert_eq!(
        known_problems(&mut found, &listed, CHECK.as_bytes(), &mut events),
        Err(Raised::Unencodable)
    );
    assert_eq!(
        (found.nets[0].known.as_str(), found.nets[0].at_most),
        ("first", 3.0)
    );
    assert_eq!(
        (found.nets[1].known.as_str(), found.nets[1].at_most),
        ("", 0.0)
    );
}

#[test]
fn a_held_nets_runs_are_marked_in_their_order() {
    let runs = [(0.36, 0.5), (0.18, 2.0), (0.27, 2.0)]
        .into_iter()
        .enumerate()
        .map(|(x, (narrowest_um, drop_mv))| Run {
            narrowest_um,
            drop_mv,
            x_um: x as f64,
            ..Default::default()
        })
        .collect();
    let mut found = poly_report(
        vec![Net {
            item: "vdd".into(),
            runs,
            ..Default::default()
        }],
        true,
    );
    let problems = as_taken(
        &mut found,
        &taken(&[], &[(ESTIMATE, 2.0)]),
        NARROW.as_bytes(),
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(problems, Vec::<Bytes>::new());
    let held = &found.nets[0].runs;
    assert_eq!(places(&found), vec![1.0, 2.0, 0.0]);
    assert_eq!(
        held.iter().map(|r| r.critical).collect::<Vec<_>>(),
        vec![true, true, false]
    );
    assert_eq!(
        held.iter().map(|r| r.over).collect::<Vec<_>>(),
        vec![true, true, false]
    );
}
