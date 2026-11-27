//! The resistor currents' verdict held to resistor_currents_reading.py's
//! words; its Python test holds the binding to them, and the parity probe
//! to base's.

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
