//! The wells' verdict held to high_voltage_wells_reading.py's words; its
//! Python test holds the binding to them, and the parity probe to base's.

use high_voltage_wells_report_rust_proto::ledare::WellFinding;
use pool_reading::Listed;

use super::*;

fn finding(item: &str, falls_short: bool) -> WellFinding {
    WellFinding {
        item: item.into(),
        wells: 1,
        marked: 0,
        volts: 5.123456,
        above_v: 3.6,
        high: true,
        falls_short,
        x_um: 1.5,
        y_um: 2.0,
        ..Default::default()
    }
}

fn report() -> Report {
    Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state typical".into()],
        well_count: 2,
        wells: vec![finding("vdd", true), finding("mid", false)],
        ..Default::default()
    }
}

#[test]
fn a_net_is_described_as_the_python_describes_it() {
    assert_eq!(
        describe(&finding("vdd", true)),
        "vdd, 1 well (0 marked), 5.123 V, above 3.6 V; unmarked at (1.5, 2) um"
    );
}

#[test]
fn the_verdict_marks_what_the_target_lists() {
    let known = [
        (
            b"mid".to_vec(),
            Listed {
                why: b"w".to_vec(),
                at_most: None,
            },
        ),
        (
            b"gone".to_vec(),
            Listed {
                why: b"x".to_vec(),
                at_most: None,
            },
        ),
    ];
    let (verdict, marks) = judge(&report(), b"//t:block", b"", &known);
    let words: Vec<String> = verdict
        .into_iter()
        .map(|w| String::from_utf8(w).unwrap())
        .collect();
    assert_eq!(words.len(), 3, "{words:?}");
    assert!(words[0].starts_with("known_violations lists gone, which no well"));
    assert!(words[1].starts_with("known_violations lists mid, which no longer falls short"));
    assert!(words[2].starts_with("vdd's wells are above 3.6 V without  over them"));
    assert_eq!(marks.known, [(1, b"w".to_vec())]);
}

/// The opt-out's reason and a listed net's name and why cross as their
/// code points, a lone surrogate among them, as the Python held them: of a
/// block without an n-well, the listed net's refusal, whatever the reason.
#[test]
fn a_lone_surrogate_reaches_the_words() {
    let known = [(
        b"n\xed\xb2\x80".to_vec(),
        Listed {
            why: b"\xed\xa0\x80".to_vec(),
            at_most: None,
        },
    )];
    let without = Report {
        well_count: 0,
        wells: Vec::new(),
        ..report()
    };
    let (verdict, marks) = judge(&without, b"//t:block", b"\xed\xa0\x80", &known);
    assert_eq!(
        verdict,
        [
            b"the target lists n\xed\xb2\x80 for high_voltage_wells, but block has no n-well on \
           gf180mcuD: remove it"
                .to_vec()
        ]
    );
    assert_eq!(marks, Marks::default());
    // A block with one: the opt-out marks the report with its reason.
    let (verdict, marks) = judge(&report(), b"//t:block", b"\xed\xa0\x80", &known);
    assert_eq!(verdict.len(), 1);
    assert!(verdict[0].starts_with(b"//t:block's unchecked names electromigration ('\\ud800')"));
    assert_eq!(marks.unchecked.as_deref(), None);
}

#[test]
fn a_summary_without_its_rule_s_voltage_is_refused() {
    assert_eq!(
        summary(&report()),
        Err("a quantity without its value".to_string())
    );
}
