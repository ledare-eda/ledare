//! The checks that the program judges, as reading.py judged them.

use std::path::PathBuf;

use super::*;

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// The hot carrier test of a report whose findings are over their figure
/// and listed nowhere: its problems after a blank line, then what the
/// target would list, scoped to the target's own name, of its label.
#[test]
fn a_failing_hot_carrier_test_says_what_to_list() {
    use buffa::Message;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use hot_carriers_report_rust_proto::ledare::{
        HotCarrierDevice, HotCarrierFinding, HotCarrierPoint,
    };
    let found = |item: &str, value: f64| HotCarrierFinding {
        item: item.into(),
        value,
        beyond_v: value - 0.003,
        limit: 1.815,
        ratio: value / 1.815,
        over: true,
        current_ua: 50.0,
        estimates: vec!["estimated_hot_carriers".into()],
        ..Default::default()
    };
    let mut device = HotCarrierDevice {
        device: "M1".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        length_um: 0.28,
        width_um: 1.0,
        forward: vec![HotCarrierPoint {
            current_ua: 50.0,
            volts: 3.0,
            beyond_v: 2.997,
            state: "cycling".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    *device.drain.get_or_insert_default() = found("M1: V_DS", 3.0);
    let report = HotCarriersReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the activity cycling".into()],
        guideline: true,
        activities: vec!["cycling".into()],
        fraction: 0.5,
        na_per_square: 100.0,
        mosfets: 1,
        devices: vec![device],
        estimated: vec![EstimatedFigure {
            hazard: "hot_carriers".into(),
            field: "drain".into(),
            estimate: "estimated_hot_carriers".into(),
            held: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let at = directory("hot_carriers");
    let path = at.join("report.binpb");
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let args = tests_program::command::parse(
        "reading",
        tests_program::command::READING,
        &[
            "hot_carriers".to_string(),
            format!("--report={}", path.display()),
            "--block=//blocks/toy:target".to_string(),
        ],
    )
    .expect("parsed");
    let mut out = Vec::new();
    assert_eq!(hot_carriers(&args, &at, &mut out), Ok(false));
    let said = String::from_utf8(out).unwrap();
    assert!(
        said.contains("\n\nThe hot carrier check fails:\n  "),
        "{said}"
    );
    assert!(said.contains("target: \"target\""), "{said}");
    assert!(!said.contains("//blocks/toy"), "{said}");
}

/// A wire of `net`'s `layer` over its limit, `ratio` of it, of the child
/// `child` placed there, where given, which names the net `instance_net`.
fn over(
    net: &str,
    layer: &str,
    ratio: f64,
    child: &str,
    instance_net: &str,
) -> electromigration_report_rust_proto::ledare::NetCurrent {
    use electromigration_report_rust_proto::ledare::{LayerCurrent, NetCurrent, WireCurrent};
    let wire = WireCurrent {
        value_ma: ratio,
        limit_ma: 1.0,
        ratio,
        width_um: 0.4,
        state: "on".into(),
        resistances: "typical".into(),
        exit: "the pin".into(),
        shapes: vec!["(0, 0)-(10, 0.4) um".into()],
        child: child.into(),
        instance: if child.is_empty() { "" } else { "X1" }.into(),
        instance_net: instance_net.into(),
        ..Default::default()
    };
    NetCurrent {
        net: net.into(),
        amperes: 1e-3,
        layers: vec![LayerCurrent {
            layer: layer.into(),
            worst: buffa::MessageField::some(wire.clone()),
            over: vec![wire],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The electromigration test of a report of `nets`, of a spec that
/// declares its DC state, by its target "//t:c", of `arguments`, after
/// the command and the report; what it said, or what it raised.
fn electromigration_of(
    name: &str,
    nets: Vec<electromigration_report_rust_proto::ledare::NetCurrent>,
    arguments: &[String],
) -> Result<(bool, String), Raised> {
    use buffa::Message;
    let report = ElectromigrationReport {
        cell: "c".into(),
        pdk: "gf180mcuD".into(),
        states: vec!["on".into()],
        declared: vec!["on".into()],
        nets,
        ..Default::default()
    };
    let at = directory(name);
    let path = at.join("report.binpb");
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let mut given = vec![
        "electromigration".to_string(),
        format!("--report={}", path.display()),
        "--block=//t:c".to_string(),
    ];
    given.extend_from_slice(arguments);
    let args = tests_program::command::parse("reading", tests_program::command::READING, &given)
        .expect("parsed");
    let mut out = Vec::new();
    let passed = electromigration(&args, &at, &mut out)?;
    Ok((passed, String::from_utf8(out).unwrap()))
}

/// The electromigration test's arguments, of `arguments` after the command,
/// a report and a target that the entries' reading doesn't read.
fn parsed(arguments: &[String]) -> Arguments {
    let mut given = vec![
        "electromigration".to_string(),
        "--report=unread.binpb".to_string(),
        "--block=//t:c".to_string(),
    ];
    given.extend_from_slice(arguments);
    tests_program::command::parse("reading", tests_program::command::READING, &given)
        .expect("parsed")
}

/// An entry of the check, by `net` and `layer`, as `wires_of` gives it.
fn entry(
    net: &str,
    layer: &str,
    at_most: f64,
    why: &str,
) -> (
    electromigration_reading::Wire,
    electromigration_reading::Known,
) {
    (
        (net.as_bytes().to_vec(), layer.as_bytes().to_vec()),
        electromigration_reading::Known {
            at_most,
            why: why.as_bytes().to_vec(),
        },
    )
}

/// `items`, each a name, a pin and why, written as `check`'s entries in a
/// file of `name` in `at`, its path.
fn listing(at: &Path, name: &str, check: &str, items: &[(&str, Option<f64>, &str)]) -> String {
    use buffa::Message;
    use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};
    let path = at.join(format!("{name}.binpb"));
    let message = CheckExceptions {
        check: check.into(),
        items: (items.iter())
            .map(|(item, at_most, why)| ExtractedItem {
                name: (*item).into(),
                at_most: *at_most,
                why: (*why).into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    std::fs::write(&path, message.encode_to_vec()).unwrap();
    path.display().to_string()
}

/// `--listed` gives the check's extracted exceptions, each a net and a
/// layer as the check names them, by the net, which may hold ": ", and the
/// layer, and why, which may hold "|"; an entry that isn't a net and a
/// layer with a pin is refused, as is another check's listing.
#[test]
fn the_electromigration_test_reads_the_listed_wires() {
    let at = directory("electromigration_listed");
    let valid = listing(
        &at,
        "valid",
        "electromigration",
        &[
            ("vss: via1", Some(2.2), "a reason, with | in it"),
            ("X1/a: b: m1", Some(3.0), "why"),
        ],
    );
    let nets = || {
        vec![
            over("vss", "via1", 2.0, "", ""),
            over("X1/a: b", "m1", 2.5, "", ""),
        ]
    };
    let (passed, said) = electromigration_of(
        "electromigration_listed_valid",
        nets(),
        &[format!("--listed=electromigration|{valid}")],
    )
    .expect("judged");
    assert!(passed, "{said}");
    assert!(
        said.contains("known, at most 2.2: a reason, with | in it"),
        "{said}"
    );
    assert!(said.contains("known, at most 3: why"), "{said}");
    // The entries exactly, as the test reads them (`pool_read`, `wires_of`).
    let args = parsed(&[format!("--listed=electromigration|{valid}")]);
    let (entries, no_check) = pool_read(&args, electromigration_reading::CHECK).expect("read");
    assert_eq!(no_check, "");
    assert_eq!(
        wires_of(&entries),
        Ok(vec![
            entry("vss", "via1", 2.2, "a reason, with | in it"),
            entry("X1/a: b", "m1", 3.0, "why"),
        ])
    );
    for (name, item, at_most) in [
        ("no_layer", "vss", Some(2.2)),
        ("no_at_most", "vss: via1", None),
    ] {
        let file = listing(&at, name, "electromigration", &[(item, at_most, "why")]);
        assert_eq!(
            electromigration_of(name, nets(), &[format!("--listed=electromigration|{file}")]),
            Err(Raised::new(
                "ValueError",
                format!(
                    "electromigration lists {item}, which isn't a net and a layer with the worst \
                     ratio to its limit that it accepts"
                )
            )),
            "{name}"
        );
    }
    let matching = listing(
        &at,
        "matching",
        "matching",
        &[("M1/M2: dummies", None, "why")],
    );
    let refused = electromigration_of(
        "electromigration_listed_matching",
        nets(),
        &[format!("--listed=matching|{matching}")],
    )
    .expect_err("another check's listing");
    assert_eq!(refused.class, "ValueError");
    assert!(
        refused
            .words
            .ends_with("names 'matching', which this test doesn't read: it reads electromigration"),
        "{refused:?}"
    );
}

/// `--listed-child` gives what each child's own target lists, by the
/// child's target: a wire of a child's cell is marked where its own
/// target lists the net, as the child names it, and the layer, and not
/// where another child's does.
#[test]
fn the_electromigration_test_reads_what_each_child_lists() {
    let at = directory("electromigration_children");
    let inverter = listing(
        &at,
        "inverter",
        "electromigration",
        &[
            ("vdd: m1", Some(1.5), "why, with | in it"),
            ("vss: via1", Some(2.0), "why"),
        ],
    );
    let buffer = listing(
        &at,
        "buffer",
        "electromigration",
        &[("y: m2", Some(3.0), "its own")],
    );
    let own = listing(
        &at,
        "own",
        "electromigration",
        &[
            ("top_vdd: m1", Some(3.0), "the parent's"),
            ("top_vss: via1", Some(3.0), "the parent's"),
            ("out: m2", Some(3.0), "the parent's"),
            ("other: m1", Some(3.0), "the parent's"),
        ],
    );
    let nets = vec![
        over("top_vdd", "m1", 2.0, "//t:inverter", "vdd"),
        over("top_vss", "via1", 2.0, "//t:inverter", "vss"),
        over("out", "m2", 2.0, "//t:buffer", "y"),
        over("other", "m1", 2.0, "//t:buffer", "vdd"),
    ];
    let (passed, said) = electromigration_of(
        "electromigration_children_run",
        nets,
        &[
            format!("--listed=electromigration|{own}"),
            format!("--listed-child=//t:inverter|electromigration|{inverter}"),
            format!("--listed-child=//t:buffer|electromigration|{buffer}"),
        ],
    )
    .expect("judged");
    assert!(passed, "{said}");
    // What each child's target lists, exactly, read as the test reads it
    // (`listing::listed_children`, `wires_of`), which marks by its keys.
    let args = parsed(&[
        format!("--listed-child=//t:inverter|electromigration|{inverter}"),
        format!("--listed-child=//t:buffer|electromigration|{buffer}"),
    ]);
    let (by_target, _) = listing::listed_children(
        &coded(&args.all("--listed-child")),
        &[electromigration_reading::CHECK],
        &mut reader(),
    )
    .map_err(listing_failure)
    .expect("read");
    let found: Vec<_> = (by_target.items.iter())
        .map(|(target, checks)| {
            let listed = checks
                .get(electromigration_reading::CHECK.as_bytes())
                .expect("the check");
            (target.clone(), wires_of(listed).expect("entries"))
        })
        .collect();
    assert_eq!(
        found,
        vec![
            (
                b"//t:inverter".to_vec(),
                vec![
                    entry("vdd", "m1", 1.5, "why, with | in it"),
                    entry("vss", "via1", 2.0, "why"),
                ]
            ),
            (
                b"//t:buffer".to_vec(),
                vec![entry("y", "m2", 3.0, "its own")]
            ),
        ]
    );
    let line = |net: &str| -> String {
        let start = said.find(&format!("  {net}: ")).expect("the net's line");
        said[start..]
            .lines()
            .nth(1)
            .expect("its layer's line")
            .to_string()
    };
    let marked = "some in children's cells whose targets list them too: ";
    assert!(
        line("top_vdd").contains(&format!("{marked}//t:inverter")),
        "{said}"
    );
    assert!(
        line("top_vss").contains(&format!("{marked}//t:inverter")),
        "{said}"
    );
    assert!(
        line("out").contains(&format!("{marked}//t:buffer")),
        "{said}"
    );
    assert!(!line("other").contains(marked), "{said}");
}

/// A child's listing of an entry that isn't a net and a layer with a pin
/// is refused, as base's `known_children` raised it, through the
/// electromigration test, whatever the wires: the ValueError of its words.
#[test]
fn a_childs_entry_that_isnt_a_net_and_a_layer_is_refused() {
    let at = directory("electromigration_child_refused");
    let nets = || vec![over("top_vdd", "m1", 2.0, "//t:inverter", "vdd")];
    for (name, item, at_most) in [
        ("child_no_layer", "vss", Some(2.0)),
        ("child_no_at_most", "vss: via1", None),
    ] {
        let child = listing(&at, name, "electromigration", &[(item, at_most, "why")]);
        assert_eq!(
            electromigration_of(
                name,
                nets(),
                &[format!(
                    "--listed-child=//t:inverter|electromigration|{child}"
                )],
            ),
            Err(Raised::new(
                "ValueError",
                format!(
                    "electromigration lists {item}, which isn't a net and a layer with the worst \
                     ratio to its limit that it accepts"
                )
            )),
            "{name}"
        );
    }
}

/// A file of what a target lists for `check`, its items each with why, and
/// why its `unchecked` names the check, where it does.
fn listing_file(at: &Path, check: &str, items: &[(&str, &str)], unchecked: Option<&str>) -> String {
    use buffa::Message;
    use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};
    let file = CheckExceptions {
        check: check.into(),
        items: items
            .iter()
            .map(|(name, why)| ExtractedItem {
                name: (*name).into(),
                why: (*why).into(),
                ..Default::default()
            })
            .collect(),
        unchecked_why: unchecked.map(str::to_string),
        ..Default::default()
    };
    let path = at.join(format!("{check}.binpb"));
    std::fs::write(&path, file.encode_to_vec()).unwrap();
    format!("{check}|{}", path.display())
}

/// The arguments of `command`, as the program's command line parses them.
fn command_line(command: &str, given: &[String]) -> Arguments {
    let mut argv = vec![command.to_string()];
    argv.extend(given.iter().cloned());
    tests_program::command::parse("reading", tests_program::command::READING, &argv)
        .expect("parsed")
}

/// A symmetry report of a pair whose drain capacitances differ and whose
/// group falls short of the same coupling and meets the same drops.
fn symmetry_report() -> SymmetryReport {
    use symmetry_report_rust_proto::ledare::{
        GroupParasitics, MemberComparison, ParasiticRule, SymmetryMismatch,
    };
    let rule = |name: &str, shortfalls: usize| ParasiticRule {
        rule: name.into(),
        compared: 2,
        shortfalls: vec![MemberComparison::default(); shortfalls],
        ..Default::default()
    };
    SymmetryReport {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        compared: 3,
        mismatches: vec![SymmetryMismatch {
            quantity: "capacitance between M1.d and vss".into(),
            mirror: "capacitance between M2.d and vss".into(),
            value: 1.5e-15,
            mirror_value: 1.2e-15,
            unit: "F".into(),
            ..Default::default()
        }],
        groups: vec![GroupParasitics {
            group: "M1/M2".into(),
            level: "moderate".into(),
            rules: vec![rule("same coupling", 1), rule("same drops", 0)],
            ..Default::default()
        }],
        typical_state: "typical".into(),
        ..Default::default()
    }
}

/// The symmetry test: the parasitic, the group's rule and the drops that
/// the target lists marked in the report that it writes, as reading.py's
/// `_judged` marks them, then its summary, and the drops listed of a group
/// that meets them its problem; and the target's opt-out of the check
/// itself refused.
#[test]
fn the_symmetry_test_marks_what_it_lists() {
    use buffa::Message;
    let at = directory("symmetry");
    let path = at.join("report.binpb");
    std::fs::write(&path, symmetry_report().encode_to_vec()).unwrap();
    let report = format!("--report={}", path.display());
    let parasitics = listing_file(
        &at,
        "symmetry",
        &[
            ("capacitance between M1.d and vss", "accepted"),
            ("M2/M1: same coupling", "coupled"),
        ],
        None,
    );
    let drops = listing_file(&at, "drops", &[("M2/M1", "dropped")], None);
    let args = command_line(
        "symmetry",
        &[
            report.clone(),
            format!("--listed={parasitics}"),
            format!("--listed={drops}"),
        ],
    );
    let mut out = Vec::new();
    assert_eq!(symmetry(&args, &at, &mut out), Ok(false));
    let said = String::from_utf8(out).unwrap();
    let written = std::fs::read_to_string(at.join("symmetry_report.txtpb")).unwrap();
    assert!(written.contains("known: \"accepted\""), "{written}");
    assert!(written.contains("known: \"coupled\""), "{written}");
    assert_eq!(
        said.lines().next(),
        Some(format!("Report: {}", at.join("symmetry_report.txtpb").display()).as_str())
    );
    assert_eq!(
        said.lines().nth(1),
        Some("pair has no symmetric or mirrored pairs, so no mirror images to compare"),
        "{said}"
    );
    let (_, problems) = said
        .split_once("\n\nThe symmetry check fails:\n")
        .expect(&said);
    assert_eq!(problems.lines().count(), 1, "{said}");
    assert!(
        problems.starts_with("  known_violations lists M1/M2 for drops, whose drops are within"),
        "{said}"
    );
    assert!(written.contains("known: \"dropped\""), "{written}");
    // Listed alone, its problems are none.
    let args = command_line(
        "symmetry",
        &[report.clone(), format!("--listed={parasitics}")],
    );
    let mut out = Vec::new();
    assert_eq!(symmetry(&args, &at, &mut out), Ok(true));
    assert!(!String::from_utf8(out).unwrap().contains("fails"));
    // An opt-out of the check itself, refused.
    let opted = listing_file(&at, "symmetry", &[], Some("none"));
    let args = command_line("symmetry", &[report, format!("--listed={opted}")]);
    assert_eq!(
        symmetry(&args, &at, &mut Vec::new()),
        Err(Raised::new(
            "ValueError",
            "--listed names symmetry unchecked"
        ))
    );
}

/// A matching report of a pair that falls short of its dummies, which an
/// estimate holds.
fn matching_report() -> MatchingReport {
    use matching_report_rust_proto::ledare::{MatchingGroup, MatchingRule};
    MatchingReport {
        cell: "pair".into(),
        pdk: "sky130A".into(),
        groups: vec![MatchingGroup {
            name: "M1/M2".into(),
            level: "moderate".into(),
            meets: "minimal".into(),
            rules: vec![
                MatchingRule {
                    rule: "unit devices".into(),
                    passed: true,
                    ..Default::default()
                },
                MatchingRule {
                    rule: "dummies".into(),
                    detail: "1 of 2 sides".into(),
                    limit: 2.0,
                    unit: "um".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The matching test: what is wrong with what the target takes of Ledare's
/// estimates first, then the report's problems; the rule that it lists
/// marked in the report that it writes, and an entry that names nothing
/// measured listed as unknown; and of a report of an error, nothing that
/// it lists read.
#[test]
fn the_matching_test_marks_what_it_lists() {
    use buffa::Message;
    let at = directory("matching");
    let path = at.join("report.binpb");
    std::fs::write(&path, matching_report().encode_to_vec()).unwrap();
    let report = format!("--report={}", path.display());
    let listed = listing_file(
        &at,
        "matching",
        &[("M2/M1: dummies", "on purpose"), ("M7/M8: dummies", "w")],
        None,
    );
    let args = command_line(
        "matching",
        &[
            report,
            format!("--listed={listed}"),
            "--declined-estimate=e|no such".to_string(),
        ],
    );
    let mut out = Vec::new();
    assert_eq!(matching(&args, &at, &mut out), Ok(false));
    let said = String::from_utf8(out).unwrap();
    let written = std::fs::read_to_string(at.join("matching_report.txtpb")).unwrap();
    assert!(written.contains("known: \"on purpose\""), "{written}");
    // The summary after the report's path, then the problems.
    assert_eq!(
        said.lines().nth(1),
        Some("Matching of pair on sky130A: 1 of 1 groups fall short of their level"),
        "{said}"
    );
    assert!(
        written.contains(
            "unknown: \"M7/M8: dummies for matching, but M7/M8 is no matched group of pair\""
        ),
        "{written}"
    );
    let (_, problems) = said
        .split_once("\n\nThe matching check fails:\n")
        .expect(&said);
    let problems: Vec<&str> = problems.lines().collect();
    assert!(problems[0].contains("declines e"), "{said}");
    assert!(problems[1..].iter().any(|p| p.contains("M7/M8")), "{said}");
    // Of a report of an error, what the target lists isn't read: a listing
    // that isn't there raises nothing.
    let mut failed = matching_report();
    failed.error = "fingers that can't be recognised".into();
    std::fs::write(&path, failed.encode_to_vec()).unwrap();
    let args = command_line(
        "matching",
        &[
            format!("--report={}", path.display()),
            format!("--listed=matching|{}", at.join("none.binpb").display()),
            "--declined-estimate=e|no such".to_string(),
        ],
    );
    let mut out = Vec::new();
    assert_eq!(matching(&args, &at, &mut out), Ok(false));
    let said = String::from_utf8(out).unwrap();
    assert!(!said.contains("declines e"), "{said}");
}

/// The drops' opt-out that the target's `unchecked` gives: marked in the
/// report of a spec that declares no DC state; refused, a problem, of one
/// that declares one.
#[test]
fn the_symmetry_test_judges_the_drops_opt_out() {
    use buffa::Message;
    let at = directory("symmetry_opt_out");
    let path = at.join("report.binpb");
    let drops = listing_file(&at, "drops", &[], Some("no DC state"));
    let args = command_line(
        "symmetry",
        &[
            format!("--report={}", path.display()),
            format!("--listed={drops}"),
        ],
    );
    let mut stateless = symmetry_report();
    stateless.typical_state = String::new();
    stateless.no_operating_point = "the spec declares none".into();
    for (report, marked) in [(stateless, true), (symmetry_report(), false)] {
        std::fs::write(&path, report.encode_to_vec()).unwrap();
        let mut out = Vec::new();
        let passed = symmetry(&args, &at, &mut out);
        let said = String::from_utf8(out).unwrap();
        let written = std::fs::read_to_string(at.join("symmetry_report.txtpb")).unwrap();
        assert_eq!(
            written.contains("drops_unchecked: \"no DC state\""),
            marked,
            "{written}"
        );
        assert_eq!(passed, Ok(false), "{said}");
        // The parasitic and the rule that it doesn't list, and of a spec of
        // a DC state, its opt-out.
        let (_, problems) = said
            .split_once("\n\nThe symmetry check fails:\n")
            .expect(&said);
        let problems: Vec<&str> = problems.lines().collect();
        assert_eq!(problems.len(), if marked { 2 } else { 3 }, "{said}");
        assert_eq!(
            problems.iter().any(|p| p.contains("drops")),
            !marked,
            "{said}"
        );
    }
}

/// Python's limit of an int's digits, as PYTHONINTMAXSTRDIGITS sets it,
/// by which both tests read a group's name.
#[test]
fn the_tests_read_names_within_python_s_limit() {
    use buffa::Message;
    let at = directory("digits");
    let long = format!("M{}/M2", "1".repeat(641));
    let symmetry_path = at.join("symmetry_report.binpb");
    std::fs::write(&symmetry_path, symmetry_report().encode_to_vec()).unwrap();
    let matching_path = at.join("matching_report.binpb");
    std::fs::write(&matching_path, matching_report().encode_to_vec()).unwrap();
    let parasitics = listing_file(
        &at,
        "symmetry",
        &[(&format!("{long}: same coupling"), "w")],
        None,
    );
    let rules = listing_file(&at, "matching", &[(&format!("{long}: dummies"), "w")], None);
    let run = |limit: Option<&str>| {
        // SAFETY: the tests run on one thread, which alone reads the
        // environment.
        unsafe {
            match limit {
                Some(limit) => std::env::set_var("PYTHONINTMAXSTRDIGITS", limit),
                None => std::env::remove_var("PYTHONINTMAXSTRDIGITS"),
            }
        }
        let symmetry_args = command_line(
            "symmetry",
            &[
                format!("--report={}", symmetry_path.display()),
                format!("--listed={parasitics}"),
            ],
        );
        let matching_args = command_line(
            "matching",
            &[
                format!("--report={}", matching_path.display()),
                format!("--listed={rules}"),
            ],
        );
        let found = (
            symmetry(&symmetry_args, &at, &mut Vec::new()).map_err(|r| r.class),
            matching(&matching_args, &at, &mut Vec::new()).map_err(|r| r.class),
        );
        // SAFETY: as above.
        unsafe { std::env::remove_var("PYTHONINTMAXSTRDIGITS") };
        found
    };
    let refused = Err("ValueError".to_string());
    assert_eq!(run(Some("640")), (refused.clone(), refused));
    let (symmetry_read, matching_read) = run(None);
    assert!(symmetry_read.is_ok() && matching_read.is_ok());
}

/// A rule whose estimate the target declines dropped from the report that
/// the matching test writes, as `as_taken` takes it.
#[test]
fn the_matching_test_writes_the_report_as_taken() {
    use buffa::Message;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    let at = directory("matching_taken");
    let mut report = matching_report();
    report.groups[0].rules[1].estimate = "e".into();
    report.estimated.push(EstimatedFigure {
        estimate: "e".into(),
        held: 1,
        ..Default::default()
    });
    let path = at.join("report.binpb");
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let args = command_line(
        "matching",
        &[
            format!("--report={}", path.display()),
            "--declined-estimate=e|declined".to_string(),
        ],
    );
    let mut out = Vec::new();
    matching(&args, &at, &mut out).unwrap();
    let written = std::fs::read_to_string(at.join("matching_report.txtpb")).unwrap();
    assert!(!written.contains("rule: \"dummies\""), "{written}");
    assert!(written.contains("rule: \"unit devices\""), "{written}");
}
