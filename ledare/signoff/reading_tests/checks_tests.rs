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
