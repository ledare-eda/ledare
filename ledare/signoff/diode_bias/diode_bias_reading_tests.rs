//! The diode bias's verdict held to diode_bias_reading.py's words; its
//! Python test holds the binding to them, and the parity probe to base's.

use diode_bias_report_rust_proto::ledare::DiodeFinding;

use super::*;

fn finding(volts: f64, over: bool, ratio: f64) -> DiodeFinding {
    DiodeFinding {
        item: "D1".into(),
        junction: "core: nmos".into(),
        volts,
        limit_v: 0.3,
        ratio,
        over,
        state: "typical".into(),
        condition: "tt".into(),
        time_s: Some(3.2e-9),
        ..Default::default()
    }
}

#[test]
fn a_diode_is_described_as_the_python_describes_it() {
    assert_eq!(
        describe(&finding(0.45, true, 1.5)),
        "D1, forward-biased by 0.45 V, over 0.3 V, the forward bias of core: nmos; typical at \
         tt, 3.2 ns into its period"
    );
    assert_eq!(
        describe(&finding(-1.0, false, 0.0)),
        "D1, reverse-biased throughout, by at least 1 V, within 0.3 V, the forward bias of core: \
         nmos; typical at tt, 3.2 ns into its period"
    );
}

#[test]
fn an_infinite_ratio_is_infinity_s_sign() {
    let report = Report {
        rule: "the rule".into(),
        pdk: "sky130A".into(),
        findings: vec![finding(0.45, true, f64::NEG_INFINITY)],
        ..Default::default()
    };
    let problems = rule_problems(&report, &[]);
    assert!(
        String::from_utf8_lossy(&problems[0]).contains("at ∞ of it"),
        "{problems:?}"
    );
}

#[test]
fn a_figure_of_the_block_s_holds_its_diode() {
    let mut report = Report {
        pdk: "gf180mcuD".into(),
        findings: vec![DiodeFinding {
            estimate: "e".into(),
            beyond_v: 0.5,
            ..finding(0.45, false, 0.0)
        }],
        ..Default::default()
    };
    let mut figures = Dict::new();
    let mut given = Dict::new();
    given.set(b"core: nmos", 0.3);
    figures.set(b"e", given);
    let taken = Taken {
        declined: HashSet::new(),
        figures,
    };
    let (problems, held) = as_taken(&mut report, &taken);
    assert_eq!(
        problems.len(),
        1,
        "isclose of 0.3 and its own: {problems:?}"
    );
    assert_eq!(
        held,
        [Held {
            at: 0,
            limit_v: 0.3,
            ratio: 1.5,
            over: true
        }]
    );
}

/// A figure of the block's is refused where it is the estimate's own, by
/// `math.isclose` at a relative 1e-9, of which the figures one ulp within
/// and one beyond each side are found; and two diodes refused in the same
/// words are refused once, each held to the figure.
#[test]
fn an_estimate_s_own_figure_is_refused_once() {
    // The largest and least figures within 1e-9 of 1, and the next beyond.
    let within_above = 1.000_000_000_999_999_9;
    let beyond_above = 1.000_000_001;
    let within_below = 0.999_999_999;
    let beyond_below = 0.999_999_998_999_999_9;
    let diode = |item: &str, junction: &str| DiodeFinding {
        item: item.into(),
        estimate: "e".into(),
        junction: junction.into(),
        limit_v: 1.0,
        beyond_v: 1.2,
        ..finding(0.5, false, 0.0)
    };
    let mut report = Report {
        pdk: "gf180mcuD".into(),
        findings: vec![
            diode("D1", "a"),
            diode("D2", "a"),
            diode("D3", "b"),
            diode("D4", "c"),
            diode("D5", "d"),
        ],
        ..Default::default()
    };
    let mut given = Dict::new();
    given.set(b"a", within_above);
    given.set(b"b", beyond_above);
    given.set(b"c", within_below);
    given.set(b"d", beyond_below);
    let mut figures = Dict::new();
    figures.set(b"e", given);
    let taken = Taken {
        declined: HashSet::new(),
        figures,
    };
    let (problems, held) = as_taken(&mut report, &taken);
    let refused = |junction: &str| {
        format!(
            "the target gives e's own figure of '{junction}', 1 V, on gf180mcuD: a block \
             overrides an estimate with a figure of its own, or takes it"
        )
    };
    assert_eq!(problems, [refused("a"), refused("c")]);
    let holding = |at: usize, figure: f64| Held {
        at,
        limit_v: figure,
        ratio: 0.5 / figure,
        over: true,
    };
    assert_eq!(
        held,
        [
            holding(0, within_above),
            holding(1, within_above),
            holding(2, beyond_above),
            holding(3, within_below),
            holding(4, beyond_below),
        ]
    );
    assert_eq!(
        (report.findings[0].limit_v, report.findings[1].limit_v),
        (within_above, within_above)
    );
}
