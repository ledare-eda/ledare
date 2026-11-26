use super::python_numbers::{Num, builtin_sum, in_words, three_digits};
use super::*;
use signoff_items::Ascii;

fn finger(device: &str, channel: Rect, diffusion: Rect, source: Option<Side>) -> Finger {
    Finger {
        path: String::new(),
        device: device.to_string(),
        channel,
        direction: Axis::Y,
        source,
        diffusion,
        well: Within::Out,
        region: None,
        wells: Vec::new(),
        dummy: false,
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// Two fingers side by side in one run: M1's channel at x 0 to 100 and
/// M2's at 300 to 400, each 1 um wide.
fn pair() -> Measured {
    let run = rect(-200, 0, 600, 1000);
    Measured::new(
        vec![
            finger("M1", rect(0, 0, 100, 1000), run, Some(Side::Left)),
            finger("M2", rect(300, 0, 400, 1000), run, Some(Side::Right)),
        ],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
}

fn member(name: &str) -> Member {
    Member {
        name: name.to_string(),
        own: HashSet::new(),
        class: "nfet".to_string(),
        polarity: 1,
    }
}

fn measured_rules(measured: &Measured, names: &[&str], rules: &[&str]) -> Measures {
    let members: Vec<Member> = names.iter().map(|n| member(n)).collect();
    let rules: Vec<String> = rules.iter().map(|r| r.to_string()).collect();
    measure(
        measured,
        "",
        &members,
        &rules,
        &HashSet::new(),
        None,
        &Ascii,
    )
}

fn only(found: &Measures) -> &Rule {
    assert_eq!(found.failed, None);
    match &found.outcomes[..] {
        [Outcome::Measured(rule, _)] => rule,
        other => panic!("one rule, not {other:?}"),
    }
}

#[test]
fn a_pair_s_places_as_the_python_measured_them() {
    let measured = pair();
    let rule = |name| only(&measured_rules(&measured, &["M1", "M2"], &[name])).clone();
    let unit = rule(UNIT_DEVICES);
    assert_eq!((unit.value, unit.passed), (0.0, true));
    assert_eq!(unit.detail, "every finger 1 x 0.1 um");
    assert_eq!(rule(GATE_DIRECTION).detail, "every gate along y");
    let distance = rule(DISTANCE);
    assert_eq!((distance.value, distance.limit), (0.2, 20.0));
    assert_eq!(distance.detail, "their nearest fingers 0.2 um apart");
    let centroid = rule(COMMON_CENTROID);
    assert_eq!((centroid.value, centroid.passed), (0.3, false));
    assert_eq!(centroid.detail, "centroids 0.3 um apart along x");
    let current = rule(CURRENT_DIRECTION);
    assert_eq!((current.value, current.passed), (100.0, false));
    assert_eq!(
        current.detail,
        "sources on the left: 1 of M1's 1 finger and 0 of M2's 1, 100 % apart"
    );
    let dummies = rule(DUMMIES);
    assert_eq!(dummies.value, 2.0);
    assert_eq!(
        dummies.detail,
        "at a diffusion's end: 1 of M1's 1 finger and 1 of M2's 1"
    );
}

/// The measure recurses nowhere: every rule but the same wiring and the
/// non-minimum size, of a group of 2,000 fingers, on a thread of 128 KiB of
/// stack.
#[test]
fn every_rule_runs_on_a_small_stack() {
    let fingers: Vec<Finger> = (0..2000)
        .map(|i| {
            let x = i * 300;
            let device = if i % 2 == 0 { "M1" } else { "M2" };
            let run = rect(x - 100, 0, x + 200, 1000);
            finger(device, rect(x, 0, x + 100, 1000), run, Some(Side::Left))
        })
        .collect();
    let measured = Measured::new(fingers, vec![], vec![], vec![], vec![], vec![], vec![]);
    let rules = [
        UNIT_DEVICES,
        GATE_DIRECTION,
        DISTANCE,
        SAME_WELL,
        SAME_CONTACTS,
        CURRENT_DIRECTION,
        INTERDIGITATION_RULE,
        DUMMIES,
        SAME_DIFFUSION_LENGTHS,
        SAME_METAL,
        NO_MIM,
        COMMON_CENTROID,
        DISPERSION_RULE,
        COMPACTNESS,
        SAME_WELL_EDGES,
        NO_UNRELATED,
    ];
    let found = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let found = measured_rules(&measured, &["M1", "M2"], &rules);
            (found.failed, found.outcomes.len())
        })
        .expect("a thread")
        .join()
        .expect("no overflow");
    assert_eq!(found, (None, 16));
}

#[test]
fn the_same_wiring_is_marked_in_its_place() {
    let found = measured_rules(&pair(), &["M1", "M2"], &[SAME_WIRING, DISTANCE]);
    assert_eq!(found.failed, None);
    assert_eq!(found.outcomes[0], Outcome::Wiring);
    assert!(matches!(found.outcomes[1], Outcome::Measured(..)));
}

#[test]
fn a_rule_stops_the_measure_with_the_python_s_error() {
    let measured = pair();
    // A member without fingers: its centroid is Python's 0 / 0.
    let found = measured_rules(&measured, &["M1", "M9"], &[DISTANCE]);
    assert_eq!(
        found.failed,
        Some(Failure {
            before: false,
            error: Raised::Value("min() iterable argument is empty"),
        })
    );
    let found = measured_rules(&measured, &["M1", "M9"], &[GATE_DIRECTION, COMMON_CENTROID]);
    assert_eq!(found.outcomes.len(), 1);
    assert_eq!(
        found.failed.map(|f| f.error),
        Some(Raised::ZeroDivision("division by zero"))
    );
    // The metal over the array is found before every rule.
    let found = measured_rules(&measured, &["M8", "M9"], &[DISTANCE, SAME_METAL]);
    assert_eq!(found.outcomes, Vec::new());
    assert_eq!(
        found.failed,
        Some(Failure {
            before: true,
            error: Raised::Value("no rectangles to bound"),
        })
    );
    let found = measured_rules(&measured, &["M1", "M2"], &[DISTANCE, "no such rule"]);
    assert_eq!(found.outcomes.len(), 1);
    assert_eq!(
        found.failed.map(|f| f.error),
        Some(Raised::Rule("no such rule".to_string()))
    );
    let found = measured_rules(&measured, &[], &[DISTANCE]);
    assert_eq!(
        found.failed.map(|f| f.error),
        Some(Raised::Index("list index out of range"))
    );
}

#[test]
fn the_non_minimum_size_reads_the_class_s_least() {
    let measured = pair();
    let members = [member("M1"), member("M2")];
    let rules = [NON_MINIMUM.to_string()];
    let sizes = |least: (i64, i64)| Sizes {
        multiple: 2.0,
        least: HashMap::from([(("nfet".to_string(), 1), least)]),
    };
    let held = |sizes: &Sizes| {
        measure(
            &measured,
            "",
            &members,
            &rules,
            &HashSet::new(),
            Some(sizes),
            &Ascii,
        )
    };
    let found = held(&sizes((300, 40)));
    let rule = only(&found);
    assert_eq!((rule.value, rule.passed), (2.5, true));
    assert_eq!(
        rule.detail,
        "every finger's L and W at least 2 times its class's least: the nearest, M1's L 0.1 \
         um, 2.50 times 0.04 um"
    );
    let found = held(&sizes((300, 60)));
    assert_eq!(
        only(&found).detail,
        "the L of M1 and M2, 0.1 um, 1.67 times the least, 0.06 um: below 2 times"
    );
    let found = measure(
        &measured,
        "",
        &members,
        &rules,
        &HashSet::new(),
        None,
        &Ascii,
    );
    assert_eq!(found.failed.map(|f| f.error), Some(Raised::Assertion));
    let other = Sizes {
        multiple: 2.0,
        least: HashMap::new(),
    };
    assert_eq!(
        held(&other).failed.map(|f| f.error),
        Some(Raised::Sizes("nfet".to_string(), 1))
    );
}

#[test]
fn python_s_ints_and_floats_compare_exactly() {
    let big = 1i128 << 53;
    assert!(Num::Int(big + 1).gt(Num::Float(big as f64)));
    assert!(Num::Float(big as f64).lt(Num::Int(big + 1)));
    assert!(Num::Int(-3).lt(Num::Float(-2.5)));
    assert!(Num::Int(i128::MAX).lt(Num::Float(2f64.powi(127))));
    assert!(Num::Int(i128::MIN).le(Num::Float(-(2f64.powi(127)))));
    assert!(!Num::Int(0).lt(Num::Float(f64::NAN)) && !Num::Int(0).gt(Num::Float(f64::NAN)));
    assert_eq!(Num::Int(7).minus(Num::Int(2)), Num::Int(5));
    assert_eq!(Num::Int(7).minus(Num::Float(0.5)), Num::Float(6.5));
}

#[test]
fn python_s_sum_compensates() {
    assert_eq!(builtin_sum([1e100, 1.0, -1e100]), Some(1.0));
    assert_eq!(builtin_sum([-0.0]), Some(0.0));
    assert_eq!(builtin_sum(Vec::<f64>::new()), None);
}

#[test]
fn three_digits_as_matching_rules_writes_them() {
    for (value, words) in [
        (4.6412, "4.64"),
        (0.5, "0.5"),
        (160.2, "160"),
        (999.9999, "1000"),
        (0.0, "0"),
        (-0.0, "-0"),
        (f64::INFINITY, "inf"),
        (f64::NAN, "nan"),
        (1e-7, "0.0000001"),
        (-12345.678, "-12346"),
    ] {
        assert_eq!(three_digits(value), words, "{value}");
    }
    assert_eq!(in_words::<&str>(&[]), "");
    assert_eq!(in_words(&["a"]), "a");
    assert_eq!(in_words(&["a", "b", "c"]), "a, b and c");
}
