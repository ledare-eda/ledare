//! The resistor currents' verdict held to resistor_currents_reading.py's
//! words, which the parity probe held to base's; its Python test held the
//! binding to them until 16i-15j deleted both.

use pool_reading::Listed;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding;

use super::*;

fn finding(item: &str, ratio: f64, over: bool) -> ResistorCurrentFinding {
    ResistorCurrentFinding {
        item: item.into(),
        width_um: 2.0,
        ma: 0.002,
        ma_per_um: 0.001,
        limit_ma_per_um: 0.0008,
        ratio,
        over,
        state: "typical".into(),
        condition: "tt".into(),
        ..Default::default()
    }
}

#[test]
fn a_resistor_is_described_as_the_python_describes_it() {
    assert_eq!(
        describe(&finding("R1", 1.25, true)),
        "R1, 1 uA/um (2 uA in 2 um), 1.25 of 0.8 uA/um; typical at tt"
    );
}

#[test]
fn an_entry_pins_its_ratio() {
    let report = Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["typical".into()],
        resistor_count: 1,
        resistors: vec![finding("R1", 1.25, true)],
        ..Default::default()
    };
    let known = [(
        b"R1".to_vec(),
        Listed {
            why: b"w".to_vec(),
            at_most: Some(-0.0),
        },
    )];
    let (verdict, marks) = judge(&report, b"//t:block", b"", &known, CHECK.as_bytes()).unwrap();
    assert_eq!(
        String::from_utf8(verdict[0].clone()).unwrap(),
        "R1 is 1.25 of its figure, more than the 0 that known_violations accepts: R1, 1 uA/um \
         (2 uA in 2 um), 1.25 of 0.8 uA/um; typical at tt"
    );
    // `entry.at_most or 0.0`: a pin of -0.0 is nought's.
    assert_eq!(marks.known, [(0, b"w".to_vec(), 0.0)]);
    assert_eq!(marks.known[0].2.to_bits(), 0.0f64.to_bits());
    assert_eq!(summary(&report, b"other"), Err(NotACheck));
}

/// A listed resistor's name and why, and the check, cross as their code
/// points, a lone surrogate among them, as the Python held them.
#[test]
fn a_lone_surrogate_reaches_the_words() {
    let report = Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["typical".into()],
        resistor_count: 1,
        resistors: vec![finding("R1", 0.5, false)],
        ..Default::default()
    };
    let known = [(
        b"R\xed\xa0\x80".to_vec(),
        Listed {
            why: b"\xed\xa0\x80".to_vec(),
            at_most: None,
        },
    )];
    let (verdict, marks) = judge(&report, b"//t:block", b"", &known, PREFERRED.as_bytes()).unwrap();
    assert_eq!(
        verdict,
        [
            b"known_violations lists R\xed\xa0\x80, which the preferred resistor current check \
           doesn't measure at a DC state in block on gf180mcuD"
                .to_vec()
        ]
    );
    assert!(marks.known.is_empty());
    assert_eq!(
        judge(&report, b"//t:block", b"", &known, b"\xed\xa0\x80"),
        Err(NotACheck)
    );
    assert_eq!(summary(&report, b"\xed\xa0\x80"), Err(NotACheck));
}

/// `judge`'s marks made on the report as resistor_currents_reading.py sets
/// them on its message: the opt-out's reason, then each listed resistor's
/// entry and `at_most`, by its finding, the last of two of one item.
#[test]
fn the_marks_are_made_as_the_python_makes_them() {
    let mut report = Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["typical".into()],
        resistor_count: 3,
        resistors: vec![
            finding("R1", 1.25, true),
            finding("R2", 0.5, false),
            finding("R1", 1.5, true),
        ],
        ..Default::default()
    };
    let known = [(
        b"R1".to_vec(),
        Listed {
            why: b"steered".to_vec(),
            at_most: Some(1.6),
        },
    )];
    let (_, marks) = judge(&report, b"//t:block", b"", &known, CHECK.as_bytes()).unwrap();
    let mut expected = report.clone();
    expected.resistors[2].known = "steered".into();
    expected.resistors[2].at_most = 1.6;
    apply_marks(&mut report, &marks).unwrap();
    assert_eq!(report, expected);
    // The opt-out's reason, where the block's `unchecked` says so of a
    // report that measured nothing.
    let mut none = Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        unchecked: "no DC state".into(),
        resistor_count: 1,
        ..Default::default()
    };
    let (_, marks) = judge(&none, b"//t:block", b"a test's", &[], CHECK.as_bytes()).unwrap();
    assert_eq!(marks.unchecked.as_deref(), Some(&b"a test's"[..]));
    apply_marks(&mut none, &marks).unwrap();
    assert_eq!(none.unchecked, "a test's");
}

/// A mark that the Python's assignment raises at is refused with its class
/// and words, the marks before it made and nothing of it: a resistor that
/// the report doesn't have, an index past the largest that Python reads,
/// and a str that holds a lone surrogate.
#[test]
fn a_mark_that_the_python_raises_at_is_refused() {
    let report = Report {
        resistors: vec![finding("R1", 1.25, true)],
        ..Default::default()
    };
    let marks = |unchecked: &[u8], known: KnownMarks| Marks {
        unchecked: Some(unchecked.to_vec()),
        known,
    };
    let mut found = report.clone();
    let refused = apply_marks(
        &mut found,
        &marks(
            b"why",
            vec![(0, b"w".to_vec(), 1.5), (1, b"x".to_vec(), 2.0)],
        ),
    );
    assert_eq!(
        refused.map_err(|r| r.python()),
        Err(("IndexError", "list index out of range".as_bytes().to_vec()))
    );
    let mut expected = report.clone();
    expected.unchecked = "why".into();
    expected.resistors[0].known = "w".into();
    expected.resistors[0].at_most = 1.5;
    assert_eq!(found, expected);
    let mut found = report.clone();
    let refused = apply_marks(
        &mut found,
        &marks(b"why", vec![(usize::MAX, b"w".to_vec(), 1.5)]),
    );
    assert_eq!(
        refused.map_err(|r| r.python()),
        Err((
            "TypeError",
            "list indices must be integers".as_bytes().to_vec()
        ))
    );
    assert_eq!(found.unchecked, "why");
    // The message refuses a lone surrogate, as of a run of them, by their
    // positions among the str's characters.
    let mut found = report.clone();
    let refused = apply_marks(
        &mut found,
        &marks(b"why", vec![(0, b"\xc3\xa9\xed\xa0\x80".to_vec(), 1.5)]),
    );
    assert_eq!(
        refused.map_err(|r| r.python()),
        Err((
            "UnicodeEncodeError",
            "'utf-8' codec can't encode character '\\ud800' in position 1: surrogates not allowed"
                .as_bytes()
                .to_vec()
        ))
    );
    assert_eq!(
        (found.unchecked.as_str(), found.resistors[0].known.as_str()),
        ("why", "")
    );
    assert_eq!(found.resistors[0].at_most, 0.0);
    let mut found = report.clone();
    let refused = apply_marks(&mut found, &marks(b"a\xed\xa0\x80\xed\xb0\x80", vec![]));
    assert_eq!(
        refused,
        Err(Raised::UnicodeEncode(
            "'utf-8' codec can't encode characters in position 1-2: surrogates not allowed"
                .to_string()
        ))
    );
    assert_eq!(found, report);
}

/// A block on sky130A with one load over its figure and one within it
/// (resistor_currents_reading_test.py's `_report`).
fn sky130_report() -> Report {
    use pdk_rust_proto::ledare::voltage_figures;
    let condition = "fs, passives ll, 90 °C, vdd 1.949 V";
    Report {
        cell: "block".into(),
        pdk: "sky130A".into(),
        resistor_count: 2,
        declared: vec!["the DC state steered".into()],
        no_activity: "biased at DC".into(),
        kind: voltage_figures::Kind::MODEL_VALIDITY.into(),
        source: "SkyWater's device details".into(),
        conditions: "tt, 90 °C, vdd 1.949 V".into(),
        states: vec!["steered".into()],
        resistors: vec![
            ResistorCurrentFinding {
                item: "R1".into(),
                device_class: "poly_high".into(),
                width_um: 0.7,
                ma: 0.406,
                ma_per_um: 0.58,
                limit_ma_per_um: 0.5,
                ratio: 1.16,
                over: true,
                state: "steered".into(),
                condition: condition.into(),
                ..Default::default()
            },
            ResistorCurrentFinding {
                item: "X1:R2".into(),
                device_class: "poly_high".into(),
                width_um: 0.35,
                ma: 0.1225,
                ma_per_um: 0.35,
                limit_ma_per_um: 0.5,
                ratio: 0.7,
                state: "steered".into(),
                condition: condition.into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn entry(at_most: Option<f64>, why: &str) -> Listed {
    Listed {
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
fn a_resistor_over_its_figure_that_isnt_listed() {
    let (verdict, marks) =
        judge(&sky130_report(), b"//t:block", b"", &[], CHECK.as_bytes()).unwrap();
    assert_eq!(
        words(verdict),
        [
            "R1 is over its figure, which known_violations doesn't list on sky130A: R1, 580 uA/um \
             (406 uA in 0.7 um), 1.16 of 500 uA/um; steered at fs, passives ll, 90 °C, vdd 1.949 V"
        ]
    );
    assert_eq!(marks, Marks::default());
}

#[test]
fn listed_and_accepted() {
    let mut found = sky130_report();
    let known = [(b"R1".to_vec(), entry(Some(1.2), "steered"))];
    let (verdict, marks) = judge(&found, b"//t:block", b"", &known, CHECK.as_bytes()).unwrap();
    assert_eq!(verdict, Vec::<Bytes>::new());
    apply_marks(&mut found, &marks).unwrap();
    assert_eq!(found.resistors[0].known, "steered");
    assert!(found.resistors[0].at_most.is_finite());
    assert_eq!(found.resistors[0].at_most, 1.2);
}

#[test]
fn listed_beyond_what_it_accepts() {
    let known = [(b"R1".to_vec(), entry(Some(1.1), "why"))];
    let (verdict, marks) = judge(
        &sky130_report(),
        b"//t:block",
        b"",
        &known,
        CHECK.as_bytes(),
    )
    .unwrap();
    assert_eq!(
        words(verdict),
        [
            "R1 is 1.16 of its figure, more than the 1.1 that known_violations accepts: R1, 580 \
             uA/um (406 uA in 0.7 um), 1.16 of 500 uA/um; steered at fs, passives ll, 90 °C, vdd \
             1.949 V"
        ]
    );
    assert_eq!(marks.known, [(0, b"why".to_vec(), 1.1)]);
}

#[test]
fn stale_entries() {
    let known = [
        (b"R1".to_vec(), entry(Some(1.2), "why")),
        (b"X1:R2".to_vec(), entry(Some(1.2), "why")),
        (b"R9".to_vec(), entry(Some(1.2), "why")),
    ];
    let (verdict, marks) = judge(
        &sky130_report(),
        b"//t:block",
        b"",
        &known,
        CHECK.as_bytes(),
    )
    .unwrap();
    assert_eq!(
        words(verdict),
        [
            "known_violations lists R9, which the resistor current check doesn't measure at a DC \
             state in block on sky130A",
            "known_violations lists X1:R2, which is 0.7 of its figure: remove it from the list",
        ]
    );
    assert_eq!(
        marks.known,
        [(0, b"why".to_vec(), 1.2), (1, b"why".to_vec(), 1.2)]
    );
}

#[test]
fn the_opt_out_is_refused_with_the_checks_key_and_what_it_reads() {
    let (verdict, marks) = judge(
        &sky130_report(),
        b"//t:block",
        b"logic",
        &[],
        CHECK.as_bytes(),
    )
    .unwrap();
    assert_eq!(
        words(verdict),
        [
            "//t:block's unchecked names electromigration ('logic'), which the resistor_currents \
             check follows, but its spec declares the DC state steered, at which the \
             resistor_currents check reads its resistors' currents: remove it from its exceptions \
             file, or, where the file's other targets keep it, narrow its entry's `target` to them"
        ]
    );
    assert_eq!(marks, Marks::default());
}

#[test]
fn an_error_fails_it() {
    let mut found = sky130_report();
    found.error = "//t:block on sky130A: its requirements don't set lifetime".into();
    let (verdict, marks) = judge(&found, b"//t:block", b"", &[], CHECK.as_bytes()).unwrap();
    assert_eq!(
        words(verdict),
        ["//t:block on sky130A: its requirements don't set lifetime"]
    );
    assert_eq!(marks, Marks::default());
}

#[test]
fn a_lone_surrogate_on_a_block_without_resistors() {
    let mut found = sky130_report();
    found.resistor_count = 0;
    found.resistors.clear();
    let known = [(
        b"R\xed\xb2\x80".to_vec(),
        Listed {
            why: b"\xed\xa0\x80".to_vec(),
            at_most: None,
        },
    )];
    let (verdict, marks) = judge(
        &found,
        b"//t:block",
        b"\xed\xa0\x80",
        &known,
        CHECK.as_bytes(),
    )
    .unwrap();
    assert_eq!(
        verdict,
        [
            b"the target lists R\xed\xb2\x80 for resistor_currents, but block has no resistor on \
              sky130A: remove it"
                .to_vec()
        ]
    );
    assert_eq!(marks, Marks::default());
}

#[test]
fn summary_what_it_says() {
    let mut found = sky130_report();
    found.activities.push("cycling".into());
    found.transients_unchecked = "no figure holds them".into();
    found.transients.push(ResistorCurrentFinding {
        item: "R1".into(),
        ma_per_um: 0.9,
        state: "cycling".into(),
        condition: "tt".into(),
        unchecked: "no figure holds them".into(),
        ..Default::default()
    });
    let text = summary(&found, CHECK.as_bytes()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "Resistor currents of block on sky130A, held to SkyWater's device details (model \
             validity, not a limit for a resistor's life)",
            "  At the DC states, steered, at tt, 90 °C, vdd 1.949 V, each resistor's worst:",
            "    R1, 580 uA/um (406 uA in 0.7 um), 1.16 of 500 uA/um; steered at fs, passives ll, \
             90 °C, vdd 1.949 V",
            "    X1:R2, 350 uA/um (122.5 uA in 0.35 um), 0.7 of 500 uA/um; steered at fs, \
             passives ll, 90 °C, vdd 1.949 V",
            "  1 resistor over their figures",
            "    R1, 580 uA/um (406 uA in 0.7 um), 1.16 of 500 uA/um; steered at fs, passives ll, \
             90 °C, vdd 1.949 V",
            "  Over the activities cycling, each resistor's peak:",
            "    R1, 900 uA/um; cycling at tt",
            "    unchecked: no figure holds them",
        ]
    );
}
