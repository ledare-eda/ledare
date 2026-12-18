// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks that the program judges, as reading.py judged them.

use std::path::PathBuf;

use super::*;

/// An override of an extraction's: its estimate, why and its figures, each
/// by its name, "" of one.
type Override<'a> = (&'a str, &'a str, &'a [(&'a str, f64)]);

/// The argument of a file in `at`, `name`, of what the target takes of
/// Ledare's estimates on `pdk`, as its extraction writes it
/// (`EstimateReasons`): each of `declined` with why, and each of
/// `overridden` with why and its figures, by name, "" of one.
fn estimates(
    at: &Path,
    name: &str,
    pdk: &str,
    declined: &[(&str, &str)],
    overridden: &[Override<'_>],
) -> String {
    use buffa::Message;
    use exceptions_rust_proto::ledare::{
        EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure,
        ExtractedEstimateOverride,
    };
    let path = at.join(name);
    let reasons = EstimateReasons {
        declined: declined
            .iter()
            .map(|&(estimate, why)| ExtractedEstimateDecline {
                estimate: estimate.into(),
                why: why.into(),
                ..Default::default()
            })
            .collect(),
        overridden: overridden
            .iter()
            .map(|&(estimate, why, figures)| ExtractedEstimateOverride {
                estimate: estimate.into(),
                why: why.into(),
                figures: figures
                    .iter()
                    .map(|&(name, value)| ExtractedEstimateFigure {
                        name: name.into(),
                        value,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    std::fs::write(&path, reasons.encode_to_vec()).unwrap();
    format!("--estimates={pdk}|{}", path.display())
}

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// A hot carrier report of M1, whose V_DS is over its figure.
fn hot_carriers_report() -> HotCarriersReport {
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
    HotCarriersReport {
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
    }
}

/// The hot carrier test of a report whose findings are over their figure
/// and listed nowhere: its problems after a blank line, then what the
/// target would list, scoped to the target's own name, of its label.
#[test]
fn a_failing_hot_carrier_test_says_what_to_list() {
    use buffa::Message;
    let report = hot_carriers_report();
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
        (net.to_string(), layer.to_string()),
        electromigration_reading::Known {
            at_most,
            why: why.to_string(),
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
        &[("M1+M2: end_dummies", None, "why")],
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

/// `reading electromigration` reads no `--listed-child` argument: child
/// exception files are retired from sign-off judging in favour of baseline
/// report comparison (`pool_inheritance`).
#[test]
fn the_electromigration_test_refuses_legacy_listed_child_flag() {
    let at = directory("electromigration_no_listed_child");
    let child = listing(
        &at,
        "child",
        "electromigration",
        &[("vdd: m1", Some(1.5), "why")],
    );
    let mut argv = vec![
        "electromigration".to_string(),
        "--report=r".to_string(),
        "--block=//t:top".to_string(),
        format!("--listed-child=//t:inverter|electromigration|{child}"),
    ];
    let refused = tests_program::command::parse("reading", tests_program::command::READING, &argv)
        .expect_err("legacy --listed-child must be refused");
    assert!(refused.printed().contains("--listed-child"), "{refused:?}");
    argv.pop();
    assert!(
        tests_program::command::parse("reading", tests_program::command::READING, &argv).is_ok()
    );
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
            group: "M1+M2".into(),
            level: "moderate".into(),
            rules: vec![
                rule("equal_coupling_per_unit", 1),
                rule("wiring_drop_match", 0),
            ],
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
            ("M2+M1: equal_coupling_per_unit", "coupled"),
        ],
        None,
    );
    let drops = listing_file(&at, "drops", &[("M2+M1", "dropped")], None);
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
        problems.starts_with("  known_violations lists M1+M2 for drops, whose drops are within"),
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

/// The symmetry test of a report with a group of instances that the check
/// doesn't compare beside the pair: failing unlisted, with how to list it;
/// passing where the target lists the group alone, by its members in the
/// other order, its why marked on the group in the report that it writes
/// and said beside why it isn't compared; failing where a listing is stale,
/// alongside the others' failures, or names the group twice.
#[test]
fn the_symmetry_test_judges_the_groups_it_doesn_t_compare() {
    use buffa::Message;
    use symmetry_report_rust_proto::ledare::GroupParasitics;
    let at = directory("symmetry_uncompared");
    let path = at.join("report.binpb");
    let mut with_instances = symmetry_report();
    with_instances.groups.push(GroupParasitics {
        group: "X1+X2".into(),
        level: "moderate".into(),
        not_checked: "groups of instances aren't compared yet".into(),
        members: vec!["X1".into(), "X2".into()],
        ..Default::default()
    });
    std::fs::write(&path, with_instances.encode_to_vec()).unwrap();
    let report = format!("--report={}", path.display());
    let accepted = [
        ("capacitance between M1.d and vss", "accepted"),
        ("M2+M1: equal_coupling_per_unit", "coupled"),
    ];
    let run = |items: &[(&str, &str)]| {
        let listed = listing_file(&at, "symmetry", items, None);
        let args = command_line("symmetry", &[report.clone(), format!("--listed={listed}")]);
        let mut out = Vec::new();
        let passed = symmetry(&args, &at, &mut out);
        let written = std::fs::read_to_string(at.join("symmetry_report.txtpb")).unwrap_or_default();
        (passed, String::from_utf8(out).unwrap(), written)
    };
    let (passed, said, _) = run(&accepted);
    assert_eq!(passed, Ok(false));
    let (_, problems) = said
        .split_once("\n\nThe symmetry check fails:\n")
        .expect(&said);
    assert_eq!(
        problems.trim_end(),
        "  X1+X2 isn't compared, which known_violations doesn't list for symmetry on sky130A: \
         groups of instances aren't compared yet; if the block accepts it unchecked, list the \
         group alone, X1+X2, under symmetry, with why"
    );
    let mut listed = accepted.to_vec();
    listed.push(("X2+X1", "matched in their own blocks"));
    let (passed, said, written) = run(&listed);
    assert_eq!(passed, Ok(true), "{said}");
    assert!(
        written.contains("known: \"matched in their own blocks\""),
        "{written}"
    );
    assert!(
        said.contains(
            "  X1+X2 (moderate): not compared, groups of instances aren't compared yet; known: \
             matched in their own blocks"
        ),
        "{said}"
    );
    // Stale beside a parasitic now unlisted: both fail.
    let (passed, said, _) = run(&[
        ("M2+M1: equal_coupling_per_unit", "coupled"),
        ("X2+X1", "matched in their own blocks"),
        ("M1+M2", "a pair"),
    ]);
    assert_eq!(passed, Ok(false));
    let (_, problems) = said
        .split_once("\n\nThe symmetry check fails:\n")
        .expect(&said);
    let problems: Vec<&str> = problems.lines().collect();
    assert_eq!(problems.len(), 2, "{said}");
    assert!(problems[0].starts_with("  capacitance between M1.d and vss differs"));
    assert_eq!(
        problems[1],
        "  known_violations lists M1+M2 for symmetry, which the check compares: remove it from \
         the list"
    );
    // The group twice, by its members in two orders.
    assert_eq!(
        run(&[("X2+X1", "a"), ("X1+X2", "b")]).0,
        Err(Raised::new("ValueError", "symmetry lists X1+X2 twice"))
    );
}

/// The `known` marks of a written symmetry report, each by the entry that
/// holds it, its parasitic's quantity or its rule's name.
fn marks_of(written: &str) -> Vec<(String, String)> {
    let value = |line: &str, field: &str| {
        line.trim()
            .strip_prefix(field)
            .map(|rest| rest.trim_matches('"').to_string())
    };
    let mut by = String::new();
    let mut marks = Vec::new();
    for line in written.lines() {
        if let Some(label) = value(line, "quantity: ").or_else(|| value(line, "rule: ")) {
            by = label;
        } else if let Some(known) = value(line, "known: ") {
            marks.push((by.clone(), known));
        }
    }
    marks
}

/// The symmetry test's listing files, as mirror_test.py's `test_the_arguments`
/// held listing.py's reading of them: both files read in one call, a rule's
/// group named in its members' order, M9 before M10, a placed group's
/// path kept, each with its why, of any characters, "|" and "$" among them,
/// and the drops' opt-out; each why marked on its own entry; a group listed
/// twice in two orders of its members refused; and a file of another check
/// refused.
#[test]
fn the_symmetry_test_reads_its_listing_files() {
    use buffa::Message;
    let at = directory("symmetry_listing");
    let path = at.join("report.binpb");
    std::fs::write(&path, symmetry_report().encode_to_vec()).unwrap();
    let report = format!("--report={}", path.display());
    let run = |listed: &[String]| {
        let mut given = vec![report.clone()];
        given.extend(listed.iter().map(|file| format!("--listed={file}")));
        symmetry(&command_line("symmetry", &given), &at, &mut Vec::new())
    };
    // Both files, as the program reads them (`symmetry`).
    let listed = [
        listing_file(
            &at,
            "symmetry",
            &[
                (
                    "M10+M9: equal_coupling_per_unit",
                    "the reference is centre units | all",
                ),
                ("capacitance between M1.d and vss", "it's $ wired"),
            ],
            None,
        ),
        listing_file(
            &at,
            "drops",
            &[("X1/M2+M1", "a placed block's")],
            Some("clocked"),
        ),
    ];
    let names: Vec<&str> = listed.iter().map(String::as_str).collect();
    let (entries, unchecked) = listing::listed(
        &names,
        &[layout_reading::SYMMETRY, layout_reading::DROPS_CHECK],
        &mut reader(),
    )
    .map_err(listing_failure)
    .unwrap();
    let pairs = |check: &str| -> Vec<(String, String)> {
        entries
            .get(check)
            .unwrap()
            .items
            .iter()
            .map(|(item, entry)| (item.clone(), entry.why.clone()))
            .collect()
    };
    let found = layout_reading::listing_of(&pairs("symmetry"), &pairs("drops")).unwrap();
    assert_eq!(
        found.parasitics,
        [(
            "capacitance between M1.d and vss".to_string(),
            "it's $ wired".to_string()
        )]
    );
    assert_eq!(
        found.rules,
        [(
            ("M9+M10".to_string(), "equal_coupling_per_unit".to_string()),
            "the reference is centre units | all".to_string()
        )]
    );
    assert_eq!(
        found.drops,
        [("X1/M1+M2".to_string(), "a placed block's".to_string())]
    );
    assert_eq!(unchecked.get("drops").map(String::as_str), Some("clocked"));
    // Each why marked on its own entry, the parasitic's and the rule's.
    let entries = listing_file(
        &at,
        "symmetry",
        &[
            ("capacitance between M1.d and vss", "it's $ wired"),
            (
                "M2+M1: equal_coupling_per_unit",
                "the reference is centre units | all",
            ),
        ],
        None,
    );
    assert_eq!(run(&[entries]), Ok(true));
    let written = std::fs::read_to_string(at.join("symmetry_report.txtpb")).unwrap();
    assert_eq!(
        marks_of(&written),
        [
            (
                "capacitance between M1.d and vss".to_string(),
                "it\\'s $ wired".to_string()
            ),
            (
                "equal_coupling_per_unit".to_string(),
                "the reference is centre units | all".to_string()
            ),
        ],
        "{written}"
    );
    let twice = listing_file(&at, "drops", &[("M1+M2", "a"), ("M2+M1", "b")], None);
    assert_eq!(
        run(&[twice]),
        Err(Raised::new("ValueError", "drops lists M1+M2 twice"))
    );
    let other = listing_file(&at, "matching", &[("M1+M2: end_dummies", "why")], None);
    let refused = run(&[other]).unwrap_err();
    assert_eq!(refused.class, "ValueError");
    assert!(
        refused.words.contains("names 'matching'"),
        "{}",
        refused.words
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
            name: "M1+M2".into(),
            level: "moderate".into(),
            meets: "minimal".into(),
            rules: vec![
                MatchingRule {
                    rule: "unit_devices".into(),
                    passed: true,
                    ..Default::default()
                },
                MatchingRule {
                    rule: "end_dummies".into(),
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
        &[
            ("M2+M1: end_dummies", "on purpose"),
            ("M7+M8: end_dummies", "w"),
        ],
        None,
    );
    let args = command_line(
        "matching",
        &[
            report,
            format!("--listed={listed}"),
            estimates(&at, "declined.binpb", "sky130A", &[("e", "no such")], &[]),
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
            "unknown: \"M7+M8: end_dummies for matching, but M7+M8 is no matched group of pair\""
        ),
        "{written}"
    );
    let (_, problems) = said
        .split_once("\n\nThe matching check fails:\n")
        .expect(&said);
    let problems: Vec<&str> = problems.lines().collect();
    assert!(problems[0].contains("declines e"), "{said}");
    assert!(problems[1..].iter().any(|p| p.contains("M7+M8")), "{said}");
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
            estimates(&at, "declined.binpb", "sky130A", &[("e", "no such")], &[]),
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

/// `symmetry` and `matching` ignore `PYTHONINTMAXSTRDIGITS` and have no
/// 4300-digit cap on group names.
#[test]
fn the_tests_ignore_pythonintmaxstrdigits_and_have_no_digit_cap() {
    use buffa::Message;
    let at = directory("digits");
    let medium = format!("M{}/M2", "1".repeat(641));
    let over = format!("M{}/M2", "1".repeat(4301));
    let symmetry_path = at.join("symmetry_report.binpb");
    std::fs::write(&symmetry_path, symmetry_report().encode_to_vec()).unwrap();
    let matching_path = at.join("matching_report.binpb");
    std::fs::write(&matching_path, matching_report().encode_to_vec()).unwrap();
    let run = |group: &str, limit: Option<&str>| {
        let parasitics = listing_file(
            &at,
            "symmetry",
            &[(&format!("{group}: equal_coupling_per_unit"), "w")],
            None,
        );
        let rules = listing_file(
            &at,
            "matching",
            &[(&format!("{group}: end_dummies"), "w")],
            None,
        );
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
    for group in [&medium, &over] {
        for limit in [Some("640"), Some("1"), Some("0"), None] {
            let (symmetry_read, matching_read) = run(group, limit);
            assert!(
                symmetry_read.is_ok() && matching_read.is_ok(),
                "limit={limit:?}: {symmetry_read:?} {matching_read:?}"
            );
        }
    }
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
            estimates(&at, "declined.binpb", "sky130A", &[("e", "declined")], &[]),
        ],
    );
    let mut out = Vec::new();
    matching(&args, &at, &mut out).unwrap();
    let written = std::fs::read_to_string(at.join("matching_report.txtpb")).unwrap();
    assert!(!written.contains("rule: \"end_dummies\""), "{written}");
    assert!(written.contains("rule: \"unit_devices\""), "{written}");
}

/// The arguments of `command`, as the program's command line parses them.
fn of_command(command: &str, given: &[String]) -> Arguments {
    let mut argv = vec![command.to_string()];
    argv.extend(given.iter().cloned());
    tests_program::command::parse("reading", tests_program::command::READING, &argv)
        .expect("parsed")
}

/// What `check` said of `args` in `at`, or what it raised.
fn said_of(
    check: fn(&Arguments, &Path, &mut dyn Write) -> Result<bool, Raised>,
    args: &Arguments,
    at: &Path,
) -> Result<(bool, String), Raised> {
    let mut out = Vec::new();
    let passed = check(args, at, &mut out)?;
    Ok((passed, String::from_utf8(out).unwrap()))
}

/// A voltage report of a terminal and a transient over their figures,
/// which an estimate of Ledare's holds.
fn voltages_report() -> VoltagesReport {
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use voltages_report_rust_proto::ledare::{TimePast, VoltageFinding};
    let finding = |item: &str, volts: f64| VoltageFinding {
        item: item.into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        quantity: "V_GS".into(),
        volts,
        beyond_v: volts - 0.01,
        limit_v: 1.0,
        ratio: volts,
        over: true,
        estimate: "e".into(),
        ..Default::default()
    };
    let mut transient = finding("M2: V_GS", 1.2);
    *transient.past.get_or_insert_default() = TimePast {
        fraction: 0.02,
        ..Default::default()
    };
    VoltagesReport {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["typical".into()],
        device_count: 2,
        terminals: vec![finding("M1: V_GS", 1.5)],
        transients: vec![transient],
        estimated: vec![EstimatedFigure {
            estimate: "e".into(),
            figure: "core: nmos".into(),
            firmness: "ledare's rough estimate".into(),
            held: 2,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The voltage test: the report as its target holds it, written so, by
/// what it takes of Ledare's estimates; what it would list where it fails;
/// a figure of the block's own that isn't one refused as listing.py refused
/// it; and `hold`'s KeyError, of a device of a kind that has no cause.
#[test]
fn the_voltage_test_holds_the_report_as_its_target_takes_it() {
    use buffa::Message;
    let at = directory("voltages");
    let path = at.join("report.binpb");
    std::fs::write(&path, voltages_report().encode_to_vec()).unwrap();
    let given = |more: &[&str]| {
        let mut all = vec![
            format!("--report={}", path.display()),
            "--block=//t:block".to_string(),
        ];
        all.extend(more.iter().map(|m| m.to_string()));
        of_command("voltages", &all)
    };
    let declined_estimates = estimates(
        &at,
        "declined.binpb",
        "gf180mcuD",
        &[("e", "for speed")],
        &[],
    );
    let declined = said_of(voltages, &given(&[&declined_estimates]), &at).unwrap();
    let written = std::fs::read_to_string(at.join("voltages_report.txtpb")).unwrap();
    assert!(
        written.contains("declined, as its exceptions file lists: for speed\""),
        "{written}"
    );
    assert!(declined.0, "{}", declined.1);
    // Of none, its problems, then what it would list after a blank line,
    // scoped to the target's own name.
    let (passed, said) = said_of(voltages, &given(&[]), &at).unwrap();
    assert!(!passed);
    let (_, after) = said
        .split_once("\n\nThe voltage check fails:\n")
        .expect(&said);
    let (problems, listed) = after.split_once("\n\n").expect(&said);
    assert_eq!(problems.lines().count(), 2, "{said}");
    assert!(
        listed.starts_with("For voltages on gf180mcuD, the new known_violation"),
        "{said}"
    );
    assert!(listed.contains("  target: \"block\"\n"), "{said}");
    // The block's own figure of the estimate's, held by both findings: its
    // problem once, first.
    let overridden = estimates(
        &at,
        "own_1.binpb",
        "gf180mcuD",
        &[],
        &[("e", "why", &[("core: nmos", 1.0)])],
    );
    let (_, said) = said_of(voltages, &given(&[&overridden]), &at).unwrap();
    let (_, after) = said.split_once("The voltage check fails:\n").expect(&said);
    assert!(
        after.starts_with("  the target gives e's own figure"),
        "{said}"
    );
    assert_eq!(
        said.matches("the target gives e's own figure").count(),
        1,
        "{said}"
    );
    // A transient figures file that isn't one.
    let corrupt_tf = at.join("corrupt_tf.binpb");
    std::fs::write(&corrupt_tf, b"\xff\xff").unwrap();
    let corrupt_arg = format!("--transient-figures={}", corrupt_tf.display());
    assert_eq!(
        said_of(voltages, &given(&[&corrupt_arg]), &at),
        Err(Raised::new(
            "ValueError",
            format!(
                "corrupt TransientFigures in {}: Error parsing message with type 'ledare.TransientFigures'",
                corrupt_tf.display()
            )
        ))
    );
    // A transient of a resistor's, held by the block's figures, which has no
    // cause: `hold`'s KeyError, after its marks.
    let mut odd = voltages_report();
    odd.transients[0].quantity = "forward V_DB".into();
    odd.transients[0].kind = "res".into();
    std::fs::write(&path, odd.encode_to_vec()).unwrap();
    let core_tf = at.join("core_tf.binpb");
    std::fs::write(
        &core_tf,
        exceptions_rust_proto::ledare::TransientFigures {
            figures: vec![exceptions_rust_proto::ledare::ExtractedTransientFigure {
                device_class: "core".into(),
                peak: 1.3,
                duty: 0.05,
                why: "w".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let core_tf_arg = format!("--transient-figures={}", core_tf.display());
    assert_eq!(
        said_of(
            voltages,
            &given(&[
                &estimates(
                    &at,
                    "own_2.binpb",
                    "gf180mcuD",
                    &[],
                    &[("e", "why", &[("core: nmos", 2.0)])]
                ),
                &core_tf_arg,
            ]),
            &at,
        ),
        Err(Raised::new("KeyError", "'res'"))
    );
}

/// A resistor current report of R1, over its figure.
fn resistor_currents_report() -> ResistorCurrentsReport {
    use resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding;
    ResistorCurrentsReport {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["typical".into()],
        resistor_count: 1,
        resistors: vec![ResistorCurrentFinding {
            item: "R1".into(),
            width_um: 2.0,
            ma: 0.002,
            ma_per_um: 0.001,
            limit_ma_per_um: 0.0008,
            ratio: 1.25,
            over: true,
            state: "typical".into(),
            condition: "tt".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The resistor current test and its guideline's, by the command's name:
/// the listed resistor marked in the report that it writes by the check's
/// name, and its heading the check's.
#[test]
fn the_resistor_current_tests_mark_what_they_list() {
    use buffa::Message;
    let at = directory("resistor_currents");
    let path = at.join("report.binpb");
    let report = resistor_currents_report();
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    for check in ["resistor_currents", "preferred_resistor_currents"] {
        let listed = listing(&at, check, check, &[("R1", Some(1.5), "known")]);
        let base = vec![
            format!("--report={}", path.display()),
            "--block=//t:block".to_string(),
        ];
        let mut with = base.clone();
        with.push(format!("--listed={check}|{listed}"));
        let (passed, said) = said_of(resistor_currents, &of_command(check, &with), &at).unwrap();
        assert!(passed, "{said}");
        let written = std::fs::read_to_string(at.join(format!("{check}_report.txtpb"))).unwrap();
        assert!(written.contains("known: \"known\""), "{written}");
        assert!(written.contains("at_most: 1.5"), "{written}");
        let (passed, said) = said_of(resistor_currents, &of_command(check, &base), &at).unwrap();
        assert!(!passed);
        let name = resistor_currents_reading::name(check).unwrap();
        assert!(
            said.contains(&format!("\n\nThe {name} check fails:\n  R1 ")),
            "{said}"
        );
        assert!(
            said.lines()
                .nth(1)
                .is_some_and(|l| l.starts_with("Resistor") || l.contains("block")),
            "{said}"
        );
    }
}

/// The high-voltage wells' test: the listed net marked in the report that
/// it writes; and a rule's voltage that doesn't convert, the summary's
/// QuantityError, after the report is written.
#[test]
fn the_high_voltage_wells_test_marks_what_it_lists() {
    use buffa::Message;
    use high_voltage_wells_report_rust_proto::ledare::WellFinding;
    let at = directory("high_voltage_wells");
    let path = at.join("report.binpb");
    let finding = |item: &str, falls_short: bool| WellFinding {
        item: item.into(),
        wells: 1,
        volts: 5.123456,
        above_v: 3.6,
        high: true,
        falls_short,
        ..Default::default()
    };
    let report = HighVoltageWellsReport {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state typical".into()],
        well_count: 2,
        wells: vec![finding("vdd", true), finding("mid", false)],
        ..Default::default()
    };
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let listed = listing(
        &at,
        "wells",
        "high_voltage_wells",
        &[("vdd", None, "known")],
    );
    let args = of_command(
        "high_voltage_wells",
        &[
            format!("--report={}", path.display()),
            "--block=//t:block".to_string(),
            format!("--listed=high_voltage_wells|{listed}"),
        ],
    );
    // The rule's voltage, of none, doesn't convert.
    let refused = said_of(high_voltage_wells, &args, &at).unwrap_err();
    assert_eq!(refused.class, "ledare.quantity.quantity.QuantityError");
    assert_eq!(refused.words, "a quantity without its value");
    let written = std::fs::read_to_string(at.join("high_voltage_wells_report.txtpb")).unwrap();
    assert!(written.contains("known: \"known\""), "{written}");
}

/// A diode bias report of D1, over Ledare's estimate of its figure.
fn diode_bias_report() -> DiodeBiasReport {
    use diode_bias_report_rust_proto::ledare::DiodeFinding;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    DiodeBiasReport {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        rule: "the rule".into(),
        declared: vec!["typical".into()],
        diodes: 1,
        findings: vec![DiodeFinding {
            item: "D1".into(),
            junction: "core: nmos".into(),
            volts: 0.45,
            limit_v: 0.3,
            ratio: 1.5,
            over: true,
            beyond_v: 0.5,
            estimate: "e".into(),
            state: "typical".into(),
            condition: "tt".into(),
            ..Default::default()
        }],
        estimated: vec![EstimatedFigure {
            estimate: "e".into(),
            held: 1,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The diode bias test: what the target declines of Ledare's estimate
/// judged, and its own figure holding a diode, marked in the report that
/// it writes.
#[test]
fn the_diode_bias_test_holds_a_diode_to_the_block_s_figure() {
    use buffa::Message;
    let at = directory("diode_bias");
    let path = at.join("report.binpb");
    let report = diode_bias_report();
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let given = |more: &[&str]| {
        let mut all = vec![
            format!("--report={}", path.display()),
            "--block=//t:block".to_string(),
        ];
        all.extend(more.iter().map(|m| m.to_string()));
        of_command("diode_bias", &all)
    };
    // Its own figure, which the diode is within: held, and passing.
    let (passed, said) = said_of(
        diode_bias,
        &given(&[&estimates(
            &at,
            "own.binpb",
            "gf180mcuD",
            &[],
            &[("e", "ours", &[("core: nmos", 0.6)])],
        )]),
        &at,
    )
    .unwrap();
    let written = std::fs::read_to_string(at.join("diode_bias_report.txtpb")).unwrap();
    assert!(written.contains("limit_v: 0.6"), "{written}");
    assert!(passed, "{said}");
    // A decline of the estimate, which no block declines.
    let declined = estimates(&at, "declined.binpb", "gf180mcuD", &[("e", "no")], &[]);
    let (passed, said) = said_of(diode_bias, &given(&[&declined]), &at).unwrap();
    assert!(!passed);
    let (_, problems) = said
        .split_once("\n\nThe diode bias check fails:\n")
        .expect(&said);
    assert!(
        problems.starts_with("  the target declines e on gf180mcuD"),
        "{said}"
    );
}

/// The voltage test's figures of the block's own for its devices'
/// transients, of the report's PDK alone: one that holds nothing refused, after
/// what it takes of the estimates and before the report's problems; one that
/// a transient meets marked on it, which then is no longer over; another
/// PDK's none of its. An issue of two findings once. And `hold`'s KeyError of
/// a target that opts out, before the verdict that reads no finding.
#[test]
fn the_voltage_test_holds_its_transients_to_the_block_s_figures() {
    use buffa::Message;
    use exceptions_rust_proto::ledare::CheckExceptions;
    let at = directory("voltages_figures");
    let path = at.join("report.binpb");
    std::fs::write(&path, voltages_report().encode_to_vec()).unwrap();
    let given = |more: &[String]| {
        let mut all = vec![
            format!("--report={}", path.display()),
            "--block=//t:block".to_string(),
        ];
        all.extend(more.iter().cloned());
        of_command("voltages", &all)
    };
    let of = |given: &[&str]| given.iter().map(|g| g.to_string()).collect::<Vec<_>>();
    let problems = |said: &str| -> Vec<String> {
        let (_, after) = said.split_once("The voltage check fails:\n").expect(said);
        let (problems, _) = after.split_once("\n\n").unwrap_or((after, ""));
        problems.lines().map(str::to_string).collect()
    };
    let write_tf = |name: &str, items: &[(&str, f64, f64, &str)]| -> String {
        let tf_path = at.join(name);
        std::fs::write(
            &tf_path,
            exceptions_rust_proto::ledare::TransientFigures {
                figures: items
                    .iter()
                    .map(|&(device_class, peak, duty, why)| {
                        exceptions_rust_proto::ledare::ExtractedTransientFigure {
                            device_class: device_class.into(),
                            peak,
                            duty,
                            why: why.into(),
                            ..Default::default()
                        }
                    })
                    .collect(),
                ..Default::default()
            }
            .encode_to_vec(),
        )
        .unwrap();
        format!("--transient-figures={}", tf_path.display())
    };
    let unheld = "  the target gives its own figure for io's transients on gf180mcuD, but no \
                  item of the class is over its DC figure over the activities' periods: remove it";
    let io_tf = write_tf("io_tf.binpb", &[("io", 1.5, 0.5, "w")]);
    let (_, said) = said_of(voltages, &given(&of(&[&io_tf])), &at).unwrap();
    assert_eq!(problems(&said)[0], unheld, "{said}");
    assert_eq!(problems(&said).len(), 3, "{said}");
    let empty_tf = write_tf("empty_tf.binpb", &[]);
    let (_, said) = said_of(voltages, &given(&of(&[&empty_tf])), &at).unwrap();
    assert_eq!(problems(&said).len(), 2, "{said}");
    let core_tf = write_tf("core_tf.binpb", &[("core", 1.3, 0.05, "w")]);
    let (_, said) = said_of(voltages, &given(&of(&[&core_tf])), &at).unwrap();
    let written = std::fs::read_to_string(at.join("voltages_report.txtpb")).unwrap();
    assert!(written.contains("met: true"), "{written}");
    assert_eq!(problems(&said).len(), 1, "{said}");
    // The block's own figure of the estimate's, of two quantities: their
    // issue of one message once.
    let mut two = voltages_report();
    two.transients[0].quantity = "V_DS".into();
    std::fs::write(&path, two.encode_to_vec()).unwrap();
    let (_, said) = said_of(
        voltages,
        &given(&of(&[&estimates(
            &at,
            "own_1.binpb",
            "gf180mcuD",
            &[],
            &[("e", "why", &[("core: nmos", 1.0)])],
        )])),
        &at,
    )
    .unwrap();
    assert_eq!(
        said.matches("the target gives e's own figure").count(),
        1,
        "{said}"
    );
    // `hold`'s KeyError, though the target opts out of the check.
    let mut odd = voltages_report();
    odd.transients[0].quantity = "forward V_DB".into();
    odd.transients[0].kind = "res".into();
    odd.declared = vec![];
    odd.no_operating_point = "none".into();
    odd.no_activity = "none".into();
    std::fs::write(&path, odd.encode_to_vec()).unwrap();
    let opted = at.join("opted.binpb");
    let listing = CheckExceptions {
        check: "voltages".into(),
        unchecked_why: Some("nothing".into()),
        ..Default::default()
    };
    std::fs::write(&opted, listing.encode_to_vec()).unwrap();
    // Raised before the report is written, or anything printed, as
    // `hold` raised it before the Python wrote it.
    let written = at.join("voltages_report.txtpb");
    let _ = std::fs::remove_file(&written);
    let mut out = Vec::new();
    assert_eq!(
        voltages(
            &given(&[
                estimates(
                    &at,
                    "own_2.binpb",
                    "gf180mcuD",
                    &[],
                    &[("e", "why", &[("core: nmos", 2.0)])]
                ),
                core_tf,
                format!("--listed=voltages|{}", opted.display()),
            ]),
            &at,
            &mut out,
        ),
        Err(Raised::new("KeyError", "'res'"))
    );
    assert!(out.is_empty(), "{}", String::from_utf8_lossy(&out));
    assert!(!written.exists());
}

/// The voltage test of a target that opts out of the check, as its spec
/// declares nothing to read, and lists a shortfall too, which then names
/// nothing measured (known_failure_test's `mismatched`): the report marked
/// unchecked for the opt-out's reason, and the entry its problem.
#[test]
fn the_voltage_test_of_an_opt_out_refuses_a_listed_shortfall() {
    use buffa::Message;
    use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};
    let at = directory("voltages_opt_out");
    let path = at.join("report.binpb");
    let mut report = voltages_report();
    report.declared = vec![];
    report.no_operating_point = "none".into();
    report.no_activity = "none".into();
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let listed = |items: Vec<ExtractedItem>| {
        let file = at.join("listing.binpb");
        let listing = CheckExceptions {
            check: "voltages".into(),
            items,
            unchecked_why: Some("nothing to read".into()),
            ..Default::default()
        };
        std::fs::write(&file, listing.encode_to_vec()).unwrap();
        of_command(
            "voltages",
            &[
                format!("--report={}", path.display()),
                "--block=//t:block".to_string(),
                format!("--listed=voltages|{}", file.display()),
            ],
        )
    };
    let (passed, said) = said_of(voltages, &listed(vec![]), &at).unwrap();
    assert!(passed, "{said}");
    let entry = ExtractedItem {
        name: "M1: V_GS".into(),
        why: "why".into(),
        at_most: Some(1.2),
        ..Default::default()
    };
    let (passed, said) = said_of(voltages, &listed(vec![entry]), &at).unwrap();
    assert!(!passed, "{said}");
    let (_, problems) = said
        .split_once("\n\nThe voltage check fails:\n")
        .expect(&said);
    assert_eq!(
        problems.lines().next(),
        Some(
            "  known_violations lists M1: V_GS, which the check doesn't measure on gf180mcuD: \
             nothing to read"
        ),
        "{said}"
    );
    let written = std::fs::read_to_string(at.join("voltages_report.txtpb")).unwrap();
    assert!(
        written.contains("unchecked: \"nothing to read\""),
        "{written}"
    );
}

/// The high-voltage wells' test of a rule whose voltage converts: its
/// summary, and its problems under its heading.
/// A high-voltage wells' report of vdd, whose well its rule's marker
/// doesn't cover.
fn high_voltage_wells_report() -> HighVoltageWellsReport {
    use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
    use high_voltage_wells_report_rust_proto::ledare::WellFinding;
    HighVoltageWellsReport {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state typical".into()],
        well_count: 1,
        rule: buffa::MessageField::some(HighVoltageWellRule {
            well: "Nwell".into(),
            above: buffa::MessageField::some(quantity_rust_proto::ledare::Quantity {
                value: Some(3.6),
                unit: Some("V".into()),
                ..Default::default()
            }),
            marker: "hvi".into(),
            supply_scale: 1.0,
            ..Default::default()
        }),
        wells: vec![WellFinding {
            item: "vdd".into(),
            wells: 1,
            volts: 5.0,
            above_v: 3.6,
            high: true,
            falls_short: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn the_high_voltage_wells_test_says_what_fails() {
    use buffa::Message;
    let at = directory("high_voltage_wells_rule");
    let path = at.join("report.binpb");
    let report = high_voltage_wells_report();
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let args = of_command(
        "high_voltage_wells",
        &[
            format!("--report={}", path.display()),
            "--block=//t:block".to_string(),
        ],
    );
    let (passed, said) = said_of(high_voltage_wells, &args, &at).unwrap();
    assert!(!passed);
    assert!(
        said.lines()
            .nth(1)
            .is_some_and(|l| l.starts_with("High-voltage wells of block on gf180mcuD")),
        "{said}"
    );
    let (_, problems) = said
        .split_once("\n\nThe high-voltage wells' check fails:\n")
        .expect(&said);
    assert!(problems.starts_with("  vdd"), "{said}");
}

/// The diode bias test of a target that opts out, as its spec declares
/// nothing to read: the opt-out's reason marked on the report, and its
/// summary.
#[test]
fn the_diode_bias_test_marks_its_opt_out() {
    use buffa::Message;
    use exceptions_rust_proto::ledare::CheckExceptions;
    let at = directory("diode_bias_opt_out");
    let path = at.join("report.binpb");
    let report = DiodeBiasReport {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        rule: "the rule".into(),
        diodes: 1,
        no_operating_point: "none".into(),
        no_activity: "none".into(),
        ..Default::default()
    };
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let opted = at.join("opted.binpb");
    let listing = CheckExceptions {
        check: "diode_bias".into(),
        unchecked_why: Some("nothing to read".into()),
        ..Default::default()
    };
    std::fs::write(&opted, listing.encode_to_vec()).unwrap();
    let args = of_command(
        "diode_bias",
        &[
            format!("--report={}", path.display()),
            "--block=//t:block".to_string(),
            format!("--listed=diode_bias|{}", opted.display()),
        ],
    );
    let (_, said) = said_of(diode_bias, &args, &at).unwrap();
    let written = std::fs::read_to_string(at.join("diode_bias_report.txtpb")).unwrap();
    assert!(written.contains("unchecked: \""), "{written}\n{said}");
    assert!(
        said.lines()
            .nth(1)
            .is_some_and(|l| l.starts_with("Diode bias of block on gf180mcuD")),
        "{said}"
    );
}

/// Every check that follows another's opt-out in each PDK's `PdkList`
/// follows `pool_reading::OPT_OUT`, and across the PDKs those that do are
/// the checks that read its pool beside it (pool_reading_test.py's
/// `FollowsTest.test_the_checks_of_the_pool_follow_the_electromigration_opt_out`).
#[test]
fn the_checks_of_the_pool_follow_the_electromigration_opt_out() {
    use list_rust_proto::ledare::PdkList;

    let pdks = std::env::var("PDKS").expect("PDKS");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let mut union: Vec<String> = Vec::new();
    for pdk in pdks.split(' ').filter(|s| !s.is_empty()) {
        let var = format!("{}_LIST", pdk.to_uppercase());
        let rloc = std::env::var(&var).unwrap_or_else(|_| panic!("{var} not set"));
        let path = runfiles
            .rlocation(&rloc)
            .unwrap_or_else(|| panic!("{rloc} not in runfiles"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{rloc}: {e}"));
        let list = PdkList::decode_from_slice(&bytes)
            .unwrap_or_else(|e| panic!("{pdk}'s list doesn't decode: {e}"));
        for entry in &list.checks {
            if !entry.opt_out_follows.is_empty() {
                assert_eq!(
                    entry.opt_out_follows,
                    pool_reading::OPT_OUT,
                    "{pdk} {}",
                    entry.key
                );
                if !union.contains(&entry.key) {
                    union.push(entry.key.clone());
                }
            }
        }
    }
    union.sort_unstable();
    let mut expected = vec![
        diode_bias_reading::CHECK.to_string(),
        high_voltage_wells_reading::CHECK.to_string(),
        hot_carriers_reading::CHECK.to_string(),
        poly_currents_reading::CHECK.to_string(),
        poly_currents_reading::NARROW.to_string(),
        resistor_currents_reading::CHECK.to_string(),
        resistor_currents_reading::PREFERRED.to_string(),
        voltages_reading::CHECK.to_string(),
    ];
    expected.sort_unstable();
    assert_eq!(union, expected);
}

/// Holds a pool check whose subject a block may lack to pool_reading_test.py's
/// `SubjectTest._holds`: without the subject, passes regardless of declared
/// hooks or opt-out; with it, requires the electromigration opt-out when
/// nothing is declared, passes with it, and refuses it when a hook is declared.
fn assert_subject_holds<F>(check: &str, reads: &str, mut verdict: F)
where
    F: FnMut(i32, &[&str], &str) -> Vec<String>,
{
    for declared in [&[][..], &["the DC state typical"][..]] {
        assert_eq!(
            verdict(0, declared, ""),
            Vec::<String>::new(),
            "{check} {declared:?}"
        );
        assert_eq!(
            verdict(0, declared, "a test block"),
            Vec::<String>::new(),
            "{check} {declared:?}"
        );
    }
    assert_eq!(
        verdict(1, &[], ""),
        [format!(
            "//t:block has no spec, so the {check} check has nothing to read: its target says so, \
             with why, in its exceptions file, by the electromigration check's opt-out, which the \
             {check} check follows: unchecked {{ check: \"electromigration\" target: \"block\" \
             why: \"<why>\" }}"
        )]
    );
    assert_eq!(
        verdict(1, &[], "a test block"),
        Vec::<String>::new(),
        "{check}"
    );
    assert_eq!(
        verdict(1, &["the DC state typical"], "a test block"),
        [format!(
            "//t:block's unchecked names electromigration ('a test block'), which the {check} check \
             follows, but its spec declares the DC state typical, at which the {check} check \
             reads {reads}: remove it from its exceptions file, or, where the file's other \
             targets keep it, narrow its entry's `target` to them"
        )]
    );
}

#[test]
fn subject_mosfets() {
    assert_subject_holds(
        hot_carriers_reading::CHECK,
        hot_carriers_reading::READS,
        |held, declared, no_check| {
            let mut report = HotCarriersReport {
                cell: "block".into(),
                pdk: "sky130A".into(),
                mosfets: held,
                declared: declared.iter().map(|d| (*d).to_string()).collect(),
                ..Default::default()
            };
            hot_carriers_reading::judge(
                &mut report,
                "//t:block",
                no_check,
                &[],
                &listing::Taken::default(),
                &mut Vec::new(),
            )
            .unwrap()
        },
    );
}

#[test]
fn subject_resistors() {
    for check in [
        resistor_currents_reading::CHECK,
        resistor_currents_reading::PREFERRED,
    ] {
        assert_subject_holds(
            check,
            resistor_currents_reading::READS,
            |held, declared, no_check| {
                let report = ResistorCurrentsReport {
                    cell: "block".into(),
                    pdk: "sky130A".into(),
                    resistor_count: held,
                    declared: declared.iter().map(|d| (*d).to_string()).collect(),
                    ..Default::default()
                };
                resistor_currents_reading::judge(&report, "//t:block", no_check, &[], check)
                    .unwrap()
                    .0
            },
        );
    }
}

#[test]
fn subject_n_wells() {
    assert_subject_holds(
        high_voltage_wells_reading::CHECK,
        high_voltage_wells_reading::READS,
        |held, declared, no_check| {
            let report = HighVoltageWellsReport {
                cell: "block".into(),
                pdk: "sky130A".into(),
                well_count: held,
                declared: declared.iter().map(|d| (*d).to_string()).collect(),
                ..Default::default()
            };
            high_voltage_wells_reading::judge(&report, "//t:block", no_check, &[]).0
        },
    );
}

#[test]
fn subject_poly() {
    for check in [poly_currents_reading::CHECK, poly_currents_reading::NARROW] {
        assert_subject_holds(
            check,
            poly_currents_reading::READS,
            |held, declared, no_check| {
                let mut report = PolyCurrentsReport {
                    cell: "block".into(),
                    pdk: "sky130A".into(),
                    poly_shapes: held,
                    declared: declared.iter().map(|d| (*d).to_string()).collect(),
                    ..Default::default()
                };
                poly_currents_reading::judge(
                    &mut report,
                    "//t:block",
                    no_check,
                    &[],
                    check,
                    &listing::Taken::default(),
                    &mut Vec::new(),
                )
                .unwrap()
            },
        );
    }
}

#[test]
fn subject_devices() {
    assert_subject_holds(
        voltages_reading::CHECK,
        voltages_reading::READS,
        |held, declared, no_check| {
            let mut report = VoltagesReport {
                cell: "block".into(),
                pdk: "sky130A".into(),
                device_count: held,
                declared: declared.iter().map(|d| (*d).to_string()).collect(),
                ..Default::default()
            };
            voltages_reading::judge(&mut report, "//t:block", no_check, &[], &mut Vec::new())
                .unwrap()
        },
    );
}

#[test]
fn subject_diodes() {
    assert_subject_holds(
        diode_bias_reading::CHECK,
        diode_bias_reading::READS,
        |held, declared, no_check| {
            let mut report = DiodeBiasReport {
                cell: "block".into(),
                pdk: "sky130A".into(),
                diodes: held,
                declared: declared.iter().map(|d| (*d).to_string()).collect(),
                ..Default::default()
            };
            diode_bias_reading::judge(
                &mut report,
                "//t:block",
                no_check,
                &[],
                &diode_bias_reading::Taken::default(),
            )
            .0
        },
    );
}

// A field of another wire type than its own, which Python's protobuf kept
// unknown, is none to a test's verdict, as it was none to the Python's: a
// varint at a report's `pdk` and at its first finding's `item` (a group's
// `name`), string fields 2 and 1 of each, as matching_reading_test.py's and
// pool_reading_test.py's `UnknownFieldsTest` merged them in until 16i-15j.

/// A varint at field 1.
const VARINT_AT_1: &[u8] = b"\x08\x01";

/// A varint at field 2.
const VARINT_AT_2: &[u8] = b"\x10\x01";

/// The field `number` of `payload`, length-delimited.
fn length_delimited(number: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for mut value in [number << 3 | 2, payload.len() as u64] {
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }
    out.extend_from_slice(payload);
    out
}

/// `first`, a report's repeated field `number`'s first item, with a varint
/// at its field 1; after `rest`, the report's bytes without that field's
/// items, and before a varint at the report's field 2.
fn with_wrong_wire_types(rest: Vec<u8>, number: u64, first: Vec<u8>) -> Vec<u8> {
    let mut bytes = rest;
    bytes.extend(length_delimited(
        number,
        &[first, VARINT_AT_1.to_vec()].concat(),
    ));
    bytes.extend_from_slice(VARINT_AT_2);
    bytes
}

/// What `check`, `command`, said of a report of `unknown`'s bytes, and the
/// report that it wrote, `written`, are what it said and wrote of
/// `clean`'s, the same report without the fields of another wire type than
/// their own, each of `arguments` after the report; words, not a
/// refusal.
fn assert_unknown_to_the_verdict(
    check: fn(&Arguments, &Path, &mut dyn Write) -> Result<bool, Raised>,
    command: &str,
    written: &str,
    clean: &[u8],
    unknown: &[u8],
    arguments: &[String],
) {
    let at = directory(&format!("{command}_unknown_fields"));
    let path = at.join("report.binpb");
    let judged = |bytes: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        let mut given = vec![format!("--report={}", path.display())];
        given.extend_from_slice(arguments);
        let said = said_of(check, &of_command(command, &given), &at);
        let wrote = std::fs::read_to_string(at.join(written));
        std::fs::remove_file(at.join(written)).unwrap();
        (said, wrote.unwrap())
    };
    let of_clean = judged(clean);
    assert!(of_clean.0.is_ok(), "{:?}", of_clean.0);
    assert_eq!(judged(unknown), of_clean);
}

/// The matching test's report with them, one at a group's `name`, its
/// listed rule marked as without them.
#[test]
fn a_matching_report_s_fields_of_another_wire_type_are_unknown() {
    use buffa::Message;
    let report = matching_report();
    let unknown = with_wrong_wire_types(
        MatchingReport {
            groups: Vec::new(),
            ..report.clone()
        }
        .encode_to_vec(),
        3,
        report.groups[0].encode_to_vec(),
    );
    let at = directory("matching_unknown_fields_listing");
    let listed = listing_file(
        &at,
        "matching",
        &[("M2+M1: end_dummies", "on purpose")],
        None,
    );
    assert_unknown_to_the_verdict(
        matching,
        "matching",
        "matching_report.txtpb",
        &report.encode_to_vec(),
        &unknown,
        &[format!("--listed={listed}")],
    );
}

#[test]
fn a_high_voltage_wells_report_s_fields_of_another_wire_type_are_unknown() {
    use buffa::Message;
    let report = high_voltage_wells_report();
    let unknown = with_wrong_wire_types(
        HighVoltageWellsReport {
            wells: Vec::new(),
            ..report.clone()
        }
        .encode_to_vec(),
        13,
        report.wells[0].encode_to_vec(),
    );
    assert_unknown_to_the_verdict(
        high_voltage_wells,
        "high_voltage_wells",
        "high_voltage_wells_report.txtpb",
        &report.encode_to_vec(),
        &unknown,
        &["--block=//t:block".to_string()],
    );
}

#[test]
fn a_resistor_currents_report_s_fields_of_another_wire_type_are_unknown() {
    use buffa::Message;
    let report = resistor_currents_report();
    let unknown = with_wrong_wire_types(
        ResistorCurrentsReport {
            resistors: Vec::new(),
            ..report.clone()
        }
        .encode_to_vec(),
        14,
        report.resistors[0].encode_to_vec(),
    );
    assert_unknown_to_the_verdict(
        resistor_currents,
        "resistor_currents",
        "resistor_currents_report.txtpb",
        &report.encode_to_vec(),
        &unknown,
        &["--block=//t:block".to_string()],
    );
}

#[test]
fn a_diode_bias_report_s_fields_of_another_wire_type_are_unknown() {
    use buffa::Message;
    let report = diode_bias_report();
    let unknown = with_wrong_wire_types(
        DiodeBiasReport {
            findings: Vec::new(),
            ..report.clone()
        }
        .encode_to_vec(),
        15,
        report.findings[0].encode_to_vec(),
    );
    assert_unknown_to_the_verdict(
        diode_bias,
        "diode_bias",
        "diode_bias_report.txtpb",
        &report.encode_to_vec(),
        &unknown,
        &["--block=//t:block".to_string()],
    );
}

/// The hot carrier test's report with them, one at its first device's
/// drain's `item`, its verdict, summary and what to list as without them.
#[test]
fn a_hot_carriers_report_s_fields_of_another_wire_type_are_unknown() {
    use buffa::Message;
    use hot_carriers_report_rust_proto::ledare::HotCarrierDevice;
    let report = hot_carriers_report();
    let device = &report.devices[0];
    let mut first = HotCarrierDevice {
        drain: Default::default(),
        ..device.clone()
    }
    .encode_to_vec();
    first.extend(length_delimited(
        7,
        &[device.drain.encode_to_vec(), VARINT_AT_1.to_vec()].concat(),
    ));
    let mut unknown = HotCarriersReport {
        devices: Vec::new(),
        ..report.clone()
    }
    .encode_to_vec();
    unknown.extend(length_delimited(17, &first));
    unknown.extend_from_slice(VARINT_AT_2);
    assert_unknown_to_the_verdict(
        hot_carriers,
        "hot_carriers",
        "hot_carriers_report.txtpb",
        &report.encode_to_vec(),
        &unknown,
        &["--block=//t:block".to_string()],
    );
}

/// A request of `key` of the judge, of a target without a layout where
/// `circuit_only`, as `signoff_judge --circuit-only` gives it.
fn circuit_request(circuit_only: bool) -> PoolRequest<'static> {
    PoolRequest {
        key: "voltages",
        kind: "voltages",
        report: "",
        block: "//t:block",
        listed: &[],
        transient_figures: &[],
        output_filename: "voltages_report.txtpb",
        fail_unanswered: true,
        expected_pdk: None,
        circuit_only,
        inheritance: None,
        check_entry: None,
    }
}

#[test]
fn a_target_without_a_layout_needs_no_opt_out_where_nothing_is_declared() {
    let circuit = circuit_request(true);

    // Of a spec that declares nothing, its own reasons; of none, its want of one.
    assert_eq!(
        circuit_opt_out(
            &circuit,
            String::new(),
            &[],
            "a resistor",
            "no clock",
            false
        ),
        "it has no layout, whose conductors the electromigration check holds, and a spec \
         that declares no DC state (a resistor) and no activity (no clock)"
    );
    assert_eq!(
        circuit_opt_out(&circuit, String::new(), &[], "", "", false),
        "it has no layout, whose conductors the electromigration check holds, and no spec, \
         which would declare its DC states and activities"
    );

    // The target's own opt-out, where it lists one.
    assert_eq!(
        circuit_opt_out(&circuit, "its own".into(), &[], "a", "b", false),
        "its own"
    );

    // None where the spec declares a DC state or an activity, which the
    // check reads, ...
    assert_eq!(
        circuit_opt_out(
            &circuit,
            String::new(),
            &["the activity cycling".into()],
            "",
            "",
            false
        ),
        ""
    );

    // ... where the PDK answers the hazard unchecked, whose failure without
    // an opt-out is the judge's ...
    assert_eq!(
        circuit_opt_out(&circuit, String::new(), &[], "a", "b", true),
        ""
    );

    // ... and of a target with a layout, whose electromigration check holds
    // its conductors.
    assert_eq!(
        circuit_opt_out(&circuit_request(false), String::new(), &[], "a", "b", false),
        ""
    );
}

#[test]
fn an_unanswered_report_of_a_target_without_a_layout_fails_without_an_opt_out() {
    let circuit = circuit_request(true);
    let no_check = circuit_opt_out(&circuit, String::new(), &[], "", "", true);
    let mut out = Vec::new();
    let verdict = finish_pool(
        &circuit,
        Vec::new(),
        &no_check,
        true,
        true,
        "toy answers it unchecked".into(),
        "The voltage check fails:",
        &mut out,
    )
    .unwrap();
    assert_eq!(verdict.problems.len(), 1, "{:?}", verdict.problems);
    assert_eq!(verdict.opted_out, None);
}
