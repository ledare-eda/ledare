use rules_rust_proto::drc::PurposeSource;
use signoff_table_rust_proto::ledare::signoff::table::{Failure, LeftOut};

use super::*;

/// table_test.py's RatioTest, `test_two_significant_figures`.
#[test]
fn a_ratio_has_two_significant_figures() {
    for (value, text) in [
        (0.8812, "0.88"),
        (0.99949, "1.0"),
        (1.04, "1.0"),
        (0.0771, "0.077"),
        (3.72, "3.7"),
        (12.3, "12"),
        (123.0, "120"),
        (0.0, "0"),
        (f64::INFINITY, "∞"),
    ] {
        assert_eq!(ratio(value), Ok(text.to_string()), "{value}");
    }
}

/// What table.py's `ratio` gives, or raises, where rounding shows: halves
/// of the exact binary value, powers of ten, subnormals, the largest
/// double, a negative ratio, a negative zero and infinity, and a NaN, as
/// Python 3.12 gives them.
#[test]
fn a_ratio_rounds_as_python_does() {
    for (value, text) in [
        (0.125, "0.12"),
        (0.135, "0.14"),
        (0.25, "0.25"),
        (2.25, "2.2"),
        (2.35, "2.4"),
        (0.95, "0.95"),
        (0.995, "0.99"),
        (9.95, "9.9"),
        (99.5, "100"),
        (1.0, "1.0"),
        (10.0, "10"),
        (100.0, "100"),
        (1000.0, "1000"),
        (1e-5, "0.000010"),
        (
            5e-324,
            "0.0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000049",
        ),
        (
            1e300,
            "1000000000000000052504760255204420248704468581108159154915854115511802457988908195786371375080447864043704443832883878176942523235360430575644792184786706982848387200926575803737830233794788090059368953234970799945081119038967640880074652742780142494579258788820056842838115669472196386865459400540160",
        ),
        (-0.0771, "-0.077"),
        (-0.0, "0"),
        (f64::NEG_INFINITY, "∞"),
    ] {
        assert_eq!(ratio(value), Ok(text.to_string()), "{value:e}");
    }
    assert_eq!(
        ratio(f64::NAN),
        Err("cannot convert float NaN to integer".to_string())
    );
    assert_eq!(
        ratio(f64::MAX),
        Err("rounded value too large to represent".to_string())
    );
}

#[test]
fn the_most_and_least_are_python_s() {
    assert_eq!(python_max([1.0, 3.0, 2.0]), Ok(3.0));
    assert!(python_max([f64::NAN, 3.0]).unwrap().is_nan());
    assert_eq!(python_max([1.0, f64::NAN, 3.0]), Ok(3.0));
    assert_eq!(python_min([2.0, f64::NAN, 1.0]), Ok(1.0));
    assert_eq!(
        python_max(Vec::<f64>::new()),
        Err("max() iterable argument is empty".to_string())
    );
    assert_eq!(
        python_min(Vec::<f64>::new()),
        Err("min() iterable argument is empty".to_string())
    );
}

#[test]
fn lists_in_words() {
    assert_eq!(and::<&str>(&[]), "");
    assert_eq!(and(&["a"]), "a");
    assert_eq!(and(&["a", "b"]), "a and b");
    assert_eq!(and(&["a", "b", "c"]), "a, b and c");
    assert_eq!(
        named(&["M1", "M2", "M3", "M4"], 3),
        "`M1`, `M2`, `M3` and `M4`"
    );
    assert_eq!(
        named(&["M1", "M2", "M3", "M4", "M5"], 3),
        "`M1`, `M2`, `M3` and 2 more"
    );
}

#[test]
fn sentences_are_joined_without_their_full_stops() {
    assert_eq!(
        join(&[
            " No violations. ",
            "",
            " \u{3000} ",
            "Accepts `M1`: why..",
            "Last"
        ]),
        "No violations. Accepts `M1`: why. Last"
    );
}

/// M9 before M10, the parts as `re.split(r"(\d+)")` gives them, text
/// before a number at the same place ("1" before "A", whose first part is
/// "" before "A"), other scripts' digits by their value, and the refusals
/// of Python's `int`.
#[test]
fn the_natural_order_is_table_py_s() {
    let sorted = natural_sorted(
        ["M10", "M9", "A", "1", "M1a", "M1", "M٣", "", "M01"]
            .map(String::from)
            .to_vec(),
    )
    .unwrap();
    assert_eq!(
        sorted,
        ["", "1", "A", "M1", "M01", "M1a", "M٣", "M9", "M10"]
    );
    // Tied items keep their order in a list, and are by their code points
    // in a set.
    assert_eq!(
        natural_sorted(vec!["M01".into(), "M1".into()]).unwrap(),
        ["M01", "M1"]
    );
    assert_eq!(
        natural_set(["M01", "M1", "M01"].map(String::from)).unwrap(),
        ["M01", "M1"]
    );
    assert_eq!(
        natural("M1²"),
        Err("invalid literal for int() with base 10: '²'".to_string())
    );
    let long = format!("M{}", "1".repeat(4301));
    assert_eq!(
        natural(&long),
        Err(
            "Exceeds the limit (4300 digits) for integer string conversion: value has \
             4301 digits; use sys.set_int_max_str_digits() to increase the limit"
                .to_string()
        )
    );
}

/// table_test.py's "a check that fails says what fails it": its result is
/// the test's words, after "Fails: ", "; " between them.
#[test]
fn a_check_that_fails_says_what_fails_it() {
    let problems = vec![
        "M1.1 fails, 1 violation(s) of klayout_drc sky130A_mr.drc, which \
         known_violations doesn't list for drc on sky130A"
            .to_string(),
        "known_violations lists M2.1 for drc, which names no rule of the decks that \
         ran on sky130A"
            .to_string(),
    ];
    let line = failing("DRC", "KLayout's `sky130A_mr.drc`", &problems);
    assert!(line.result.starts_with(
        "Fails: M1.1 fails, 1 violation(s) of klayout_drc sky130A_mr.drc, which \
         known_violations doesn't list for drc on sky130A; known_violations lists M2.1 \
         for drc, which names no rule of the decks that ran on sky130A"
    ));
    assert_eq!(line.rating, Rating::NOT_OK);
    assert!(line.joined);
    assert_eq!(
        line.sentences[0].of,
        Some(Of::from(Failure {
            problems,
            ..Failure::default()
        }))
    );
    // A problem that ends in a full stop is kept as the test says it, which
    // joining would drop.
    let line = failing(
        "Spec",
        "",
        &["after layout, delay: delay falls short.".into()],
    );
    assert_eq!(
        line.result,
        "Fails: after layout, delay: delay falls short."
    );
    assert!(!line.joined);
}

#[test]
fn a_check_s_title_unit_and_source() {
    assert_eq!(title("tap_distance").unwrap(), "Tap distance");
    assert_eq!(title("drc").unwrap(), "DRC");
    assert_eq!(title("U_shaped").unwrap(), "U shaped");
    assert_eq!(
        title("speed_critical_fanout").unwrap(),
        "Speed-critical fanout"
    );
    assert!(title("été").is_err());
    assert_eq!(unit("um"), "µm");
    assert_eq!(unit("um^2"), "µm²");
    assert_eq!(unit("V"), "V");
    assert_eq!(
        qualified("SkyWater's ranges", true).0,
        "SkyWater's ranges, a guideline"
    );
    assert_eq!(qualified("GF180MCU's 7.3", false).0, "GF180MCU's 7.3");
}

#[test]
fn the_hooks_read_and_the_spec_s_refusals() {
    let mut by = CheckedBy::default();
    assert_eq!(
        hooks(
            &["midway".into()],
            &["slewing".into(), "settling".into()],
            &mut by
        ),
        "the DC state midway and the activities slewing and settling"
    );
    assert_eq!(by.states, ["midway"]);
    assert_eq!(by.activities, ["slewing", "settling"]);
    assert_eq!(
        hooks(&["a".into(), "b".into()], &[], &mut CheckedBy::default()),
        "the DC states a and b"
    );
    assert_eq!(
        hooks(&[], &["s".into()], &mut CheckedBy::default()),
        "the activity s"
    );
    let refused = refusals("", "it holds still");
    assert_eq!(refused.len(), 1);
    assert_eq!(
        refused[0].words,
        "No activity: \"it holds still\", as the spec says"
    );
    assert_eq!(
        refused[0].of,
        Some(Of::from(LeftOut {
            what: vec!["activity".into()],
            why: "it holds still".into(),
            whose: Whose::SPEC.into(),
            ..LeftOut::default()
        }))
    );
    assert_eq!(
        words(&refusals("a", "b")),
        [
            "No DC state: \"a\", as the spec says",
            "No activity: \"b\", as the spec says"
        ]
    );
}

/// table_test.py's PurposesTest, "the package's reading is marked where the
/// manual states none".
#[test]
fn the_package_s_reading_is_marked_where_the_manual_states_none() {
    let read = PurposeAttribution {
        purpose: GuidelinePurpose::manufacturing_yield.into(),
        source: PurposeSource::package_reading.into(),
        reason: "the DFM guideline context".into(),
        ..PurposeAttribution::default()
    };
    let stated = PurposeAttribution {
        purpose: GuidelinePurpose::matching_variation.into(),
        source: PurposeSource::stated.into(),
        manual_words: "matching".into(),
        ..PurposeAttribution::default()
    };
    let (words, structure) = purposes(&[read.clone(), stated.clone(), read.clone()]).unwrap();
    assert_eq!(
        words,
        "manufacturing yield (the DRC package's reading) and matching variation"
    );
    assert_eq!(structure.len(), 2);
    assert!(structure[0].package_reading);
    assert!(!structure[1].package_reading);
    // A purpose that one entry states and another reads is the manual's.
    let both = PurposeAttribution {
        purpose: GuidelinePurpose::manufacturing_yield.into(),
        ..stated
    };
    assert_eq!(purposes(&[read, both]).unwrap().0, "manufacturing yield");
    let unknown = PurposeAttribution {
        purpose: 99.into(),
        ..PurposeAttribution::default()
    };
    assert_eq!(
        purposes(&[unknown]),
        Err("Enum GuidelinePurpose has no name defined for value 99".to_string())
    );
}

/// The characters that Python's `str.isspace` counts as space, as
/// `str.strip()` and `str.split()` take them (U+0009 to U+000D, U+001C to
/// U+001F, U+0020, U+0085, U+00A0, U+1680, U+2000 to U+200A, U+2028,
/// U+2029, U+202F, U+205F, U+3000), from the repository's interpreter
/// (scratch probe of the gate-words re-check).
pub(crate) const PYTHON_SPACES: [char; 29] = [
    '\u{9}', '\u{a}', '\u{b}', '\u{c}', '\u{d}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{1f}', ' ',
    '\u{85}', '\u{a0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}',
    '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{2028}', '\u{2029}',
    '\u{202f}', '\u{205f}', '\u{3000}',
];

/// Characters that Python's `str.isspace` doesn't count: controls, the
/// zero width space and no-break, and the Mongolian vowel separator.
pub(crate) const PYTHON_NON_SPACES: [char; 7] = [
    '\u{0}', '\u{7}', '\u{1b}', '\u{7f}', '\u{200b}', '\u{180e}', '\u{feff}',
];

/// `strip`, `join` and the Markdown cell take as space what Python's
/// `str.strip()`, `str.split()` and `str.isspace` do, as the repository's
/// interpreter gives them: "{c}a{c}b{c}" strips to "a{c}b" and splits to
/// "a" and "b" of a space, and is left whole of any other character.
#[test]
fn spaces_are_pythons() {
    for c in PYTHON_SPACES {
        let text = format!("{c}a{c}b{c}");
        assert_eq!(strip(&text), format!("a{c}b"), "{:?}", c);
        assert_eq!(crate::render::cell(&text), "a b", "{:?}", c);
        assert_eq!(join(&[format!("{c}a.{c}")]), "a", "{:?}", c);
    }
    for c in PYTHON_NON_SPACES {
        let text = format!("{c}a{c}b{c}");
        assert_eq!(strip(&text), text, "{:?}", c);
        assert_eq!(crate::render::cell(&text), text, "{:?}", c);
    }
}
