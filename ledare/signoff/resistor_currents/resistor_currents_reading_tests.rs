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
