//! The rules' own arithmetic and choices that tech_test.py, which tests
//! them through tech.py, can't reach: Python's formats and divisions, the
//! exact comparisons, the entries that tie, and the order in which the tap
//! distance asks for well spaces.

use std::convert::Infallible;

use buffa::Message;
use pdk_rust_proto::ledare::{
    CurrentLimit, LayerResistance, Pdk, TapDistances, TapRule, TapStep, tap_distance,
};

use super::*;

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn tech(name: &str) -> Tech {
    Tech::new(descriptor(name)).expect("the descriptor has layout rules")
}

#[test]
fn reads_each_descriptor() {
    let gf180 = tech("gf180mcuD");
    assert_eq!(gf180.name(), "gf180mcuD");
    assert_eq!(gf180.space("m1", None), Ok(230));
    assert_eq!(gf180.drawn_space("m1", None, LeastRows::default()), Ok(255));
    let kept = LeastRows::of(["poly", "diff"]);
    assert_eq!(gf180.drawn_space("poly", Some("diff"), kept), Ok(100));
    assert_eq!(gf180.relaxed_step_end(440, kept), Ok(440));
    let sky130 = tech("sky130A");
    assert_eq!(sky130.conductors(), ["li", "m1", "m2", "m3", "m4", "m5"]);
    assert_eq!(
        sky130.stack("diff", "m2").map(|cuts| cuts
            .into_iter()
            .map(|i| sky130.pdk().layout.cuts[i].name.as_str())
            .collect::<Vec<_>>()),
        Ok(vec!["contact", "mcon", "via1"]),
    );
}

#[test]
fn a_descriptor_without_layout_rules_is_refused() {
    let bare = Pdk {
        name: "bare".to_string(),
        grid_nm: 5,
        ..Default::default()
    };
    assert_eq!(
        Tech::new(bare).err(),
        Some(Error::Rules(
            "bare's descriptor has no layout rules".to_string()
        )),
    );
}

#[test]
fn a_grid_of_0_snaps_nothing() {
    let mut pdk = descriptor("gf180mcuD");
    pdk.grid_nm = 0;
    let tech = Tech::new(pdk).expect("it has layout rules");
    assert_eq!(tech.snap_up(10), Err(Error::NoGrid));
    assert_eq!(tech.snap_down(10), Err(Error::NoGrid));
    assert_eq!(tech.relaxed_width("m1"), Err(Error::NoGrid));
    assert_eq!(tech.space("m1", None), Ok(230));
}

#[test]
fn divisions_round_down_as_pythons() {
    for (a, b, quotient) in [
        (7, 5, 1),
        (-7, 5, -2),
        (7, -5, -2),
        (-7, -5, 1),
        (-10, 5, -2),
        (0, 5, 0),
    ] {
        assert_eq!(floor_div(a, b), Ok(quotient), "{a} // {b}");
    }
    assert_eq!(floor_div(1, 0), Err(Error::NoGrid));
    assert_eq!(floor_div(i64::MIN, -1), Err(Error::Overflow));
    let tech = tech("sky130A");
    assert_eq!(tech.snap_up(i64::MIN), Err(Error::Overflow));
    assert_eq!(tech.snap_up(i64::MAX), Err(Error::Overflow));
    assert_eq!(tech.snap_down(i64::MIN), Err(Error::Overflow));
    assert_eq!(tech.snap_down(i64::MIN + 3), Ok(i64::MIN + 3));
}

#[test]
fn lengths_and_floats_compare_exactly() {
    assert!(at_most(1000, 1000.0));
    assert!(!at_most(1000, 999.999));
    assert!(at_most(999, 999.5));
    assert!(at_most(i64::MAX, f64::INFINITY));
    assert!(!at_most(i64::MIN, f64::NEG_INFINITY));
    // 2^53 + 1 isn't a float: the float nearest it is 2^53, below it.
    assert!(!at_most((1 << 53) + 1, (1u64 << 53) as f64));
    assert!(at_most(i64::MAX, 9_223_372_036_854_775_808.0));
    assert!(!at_most(0, f64::NAN));
    assert!(!above(0, f64::NAN));
    assert!(above(1, 0.5));
    assert!(!above(1, 1.0));
}

#[test]
fn floats_are_written_as_pythons_g() {
    for (value, written) in [
        (85.0, "85"),
        (130.0, "130"),
        (-40.0, "-40"),
        (27.5, "27.5"),
        (0.0, "0"),
        (-0.0, "-0"),
        (0.001, "0.001"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (123456.0, "123456"),
        (1234567.0, "1.23457e+06"),
        (1e100, "1e+100"),
        (2.5e-7, "2.5e-07"),
        (0.1 + 0.2, "0.3"),
        (999999.5, "1e+06"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
        (f64::NAN, "nan"),
    ] {
        assert_eq!(format_g(value), written, "{value:?}");
    }
}

#[test]
fn names_are_written_as_pythons_repr() {
    assert_eq!(repr("m9"), "'m9'");
    assert_eq!(repr(""), "''");
    assert_eq!(repr("it's"), "\"it's\"");
    assert_eq!(repr("'\""), "'\\'\"'");
    assert_eq!(repr("a\\b\n\t\u{1}"), "'a\\\\b\\n\\t\\x01'");
    assert_eq!(repr("µm"), "'µm'");
}

#[test]
fn an_entry_that_names_more_wins_and_a_tie_gives_none() {
    let limit = |below: &str, ma: f64| CurrentLimit {
        layer: "contact".to_string(),
        below: below.to_string(),
        unidirectional_ma: ma,
        ..Default::default()
    };
    let limits = [limit("", 1.0), limit("poly", 2.0)];
    let found = |below: &str| {
        entry(limits.iter(), |l| [l.below.as_str(), ""], below, "").map(|l| l.unidirectional_ma)
    };
    assert_eq!(found("poly"), Some(2.0));
    assert_eq!(found("diff"), Some(1.0));
    assert_eq!(found(""), Some(1.0));
    let tied = [limit("poly", 1.0), limit("poly", 2.0)];
    assert!(entry(tied.iter(), |l| [l.below.as_str(), ""], "poly", "").is_none());
    let resistance = |below: &str, implant: &str| LayerResistance {
        layer: "contact".to_string(),
        below: below.to_string(),
        implant: implant.to_string(),
        ..Default::default()
    };
    // One that names the conductor and one the implant name as much.
    let halves = [resistance("diff", ""), resistance("", "nplus")];
    fn fields(e: &LayerResistance) -> [&str; 2] {
        [e.below.as_str(), e.implant.as_str()]
    }
    assert!(entry(halves.iter(), fields, "diff", "nplus").is_none());
    assert!(entry(halves.iter(), fields, "tap", "pplus").is_none());
}

/// gf180mcuD's descriptor, with these tap rules of the core devices alone.
fn tap_rules(rules: Vec<TapRule>) -> Tech {
    let mut pdk = descriptor("gf180mcuD");
    let hazard = pdk
        .signoff
        .get_or_insert_default()
        .tap_distance
        .get_or_insert_default();
    hazard.answer = Some(tap_distance::Answer::Limits(Box::new(TapDistances {
        rules,
        ..Default::default()
    })));
    Tech::new(pdk).expect("it has layout rules")
}

fn rule(within: i64, steps: &[(i64, i64)]) -> TapRule {
    TapRule {
        device_class: "core".to_string(),
        well_space_within_nm: within,
        steps: steps
            .iter()
            .map(|&(well_space_nm, distance_nm)| TapStep {
                well_space_nm,
                distance_nm,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_space_below_every_step_has_no_step() {
    let tech = tap_rules(vec![rule(5000, &[(0, 10_000), (1000, 20_000)])]);
    for space in [f64::NAN, -1.0] {
        let mut well_space = |_: i64| Ok::<f64, Infallible>(space);
        assert_eq!(
            tech.tap_distance("core", &mut well_space),
            Err(TapError::Tech(Error::NoStep)),
        );
    }
}

#[test]
fn the_well_space_is_asked_in_pythons_order_and_its_error_kept() {
    let tech = tap_rules(vec![
        rule(5000, &[(0, 10_000), (1000, 20_000)]),
        rule(9000, &[(0, 15_000), (2000, 30_000)]),
    ]);
    let mut asked = Vec::new();
    let mut well_space = |within: i64| {
        asked.push(within);
        Ok::<f64, Infallible>(0.0)
    };
    let limits = tech.tap_limits("core", &mut well_space);
    assert_eq!(
        limits,
        Ok(vec![
            (10_000, vec![]),
            (15_000, vec![(5000, 1000)]),
            (20_000, vec![(5000, 1000), (9000, 2000)]),
        ]),
    );
    // The base, the ways, then each combination but the first, which is
    // the base's: (none, 9 um's), (5 um's, none), (5 um's, 9 um's).
    assert_eq!(
        asked,
        [5000, 9000, 5000, 9000, 5000, 9000, 5000, 9000, 5000, 9000],
    );
    let mut failing = |within: i64| {
        if within == 9000 {
            Err("no space")
        } else {
            Ok(0.0)
        }
    };
    assert_eq!(
        tech.tap_distance("core", &mut failing),
        Err(TapError::WellSpace("no space")),
    );
}

#[test]
fn least_rows_are_named_by_their_layers() {
    assert_eq!(LeastRows::of([]), LeastRows::default());
    assert_eq!(
        LeastRows::of(["poly", "m1"]),
        LeastRows {
            poly: true,
            diff: false,
        },
    );
    assert_eq!(
        LeastRows::of(["diff"]),
        LeastRows {
            poly: false,
            diff: true,
        },
    );
}

#[test]
fn a_step_past_a_floats_precision_keeps_its_whole_nm() {
    // 2^53 + 1, which no float holds: widened to it, the space reaches the
    // step, as Python's int does, where the float nearest it, 2^53, would
    // not.
    let step = (1 << 53) + 1;
    let tech = tap_rules(vec![rule(5000, &[(0, 10_000), (step, 20_000)])]);
    let mut well_space = |_: i64| Ok::<f64, Infallible>(0.0);
    assert_eq!(
        tech.tap_limits("core", &mut well_space),
        Ok(vec![(10_000, vec![]), (20_000, vec![(5000, step)])]),
    );
}
