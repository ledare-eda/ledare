// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
fn wide_metal_is_wide_from_the_least_width_that_the_sign_off_decks_hold_wide() {
    // sky130A's HugeM from 3.000 um, inclusive, as the DRC package's own
    // deck reads the manual's "min. W and L 3 um" (magic_metal.drc), which
    // the lowering's orders and its proof read through `wide_space`;
    // gf180mcuD's from 10.005 um, the least on the grid past "wider than
    // 10 um", which its decks hold.
    let sky130 = tech("sky130A");
    for layer in ["m1", "m2", "m3", "m4"] {
        let wide = sky130.layer(layer).expect("a metal").wide_space_nm;
        assert_eq!(sky130.wide_space(layer, 2995), Ok(0), "{layer}");
        assert_eq!(sky130.wide_space(layer, 3000), Ok(wide), "{layer}");
    }
    let gf180 = tech("gf180mcuD");
    assert_eq!(gf180.wide_space("m5", 10_000), Ok(0));
    assert_eq!(gf180.wide_space("m5", 10_005), Ok(600));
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
    assert_eq!(gf180.conductors(), ["m1", "m2", "m3", "m4", "m5"]);
    // The MIM capacitors' top plate, which only a cut's `below` names and
    // which isn't a metal, is a wire but no conductor.
    assert_eq!(sky130.wires(), ["li", "m1", "m2", "m3", "m4", "m5", "capm"]);
    assert_eq!(gf180.wires(), ["m1", "m2", "m3", "m4", "m5", "capm"]);
    assert_eq!(
        sky130.stack("diff", "m2").map(|cuts| cuts
            .into_iter()
            .map(|i| sky130.pdk().layout.cuts[i].name.as_str())
            .collect::<Vec<_>>()),
        Ok(vec!["contact", "mcon", "via1"]),
    );
}

#[test]
fn a_metal_that_cuts_join_only_from_below_is_a_conductor() {
    // sky130A's descriptor with no cut but via1 to via4: m1, which only
    // via1 joins, from below, is a conductor, in its place bottom up, as
    // the routing's metals are; the cuts and conductors below it are gone.
    let mut pdk = descriptor("sky130A");
    let routing = ["via1", "via2", "via3", "via4"];
    pdk.layout
        .get_or_insert_default()
        .cuts
        .retain(|c| routing.contains(&c.name.as_str()));
    pdk.signoff.get_or_insert_default().electromigration = Default::default();
    let tech = Tech::new(pdk).expect("a legal descriptor");
    assert_eq!(tech.conductors(), ["m1", "m2", "m3", "m4", "m5"]);
    assert_eq!(tech.wires(), ["m1", "m2", "m3", "m4", "m5"]);
}

/// sky130A's descriptor without its electromigration limits, which name
/// its cuts, as `vary` changes it.
fn sky130_varied(vary: &dyn Fn(&mut Pdk)) -> Result<Tech> {
    let mut pdk = descriptor("sky130A");
    pdk.signoff.get_or_insert_default().electromigration = Default::default();
    vary(&mut pdk);
    Tech::new(pdk)
}

fn cuts(pdk: &mut Pdk) -> &mut Vec<pdk_rust_proto::ledare::Cut> {
    &mut pdk.layout.get_or_insert_default().cuts
}

fn cut_named<'p>(pdk: &'p mut Pdk, name: &str) -> &'p mut pdk_rust_proto::ledare::Cut {
    cuts(pdk)
        .iter_mut()
        .find(|c| c.name == name)
        .expect("a cut of the name")
}

#[test]
fn the_conductors_are_the_chain_that_the_cuts_make_in_any_order() {
    // via1 and via2 swapped, and via2 listed first: the conductors still
    // stand bottom up, as the cuts join them, where the order in which the
    // cuts first name them would put m3 below m2, or m2 and m3 below li.
    let first = |name: &'static str| {
        move |pdk: &mut Pdk| {
            let at = cuts(pdk).iter().position(|c| c.name == name).unwrap();
            let cut = cuts(pdk).remove(at);
            cuts(pdk).insert(0, cut);
        }
    };
    let swapped = |pdk: &mut Pdk| {
        let at = |pdk: &mut Pdk, name: &str| cuts(pdk).iter().position(|c| c.name == name);
        let (one, two) = (at(pdk, "via1").unwrap(), at(pdk, "via2").unwrap());
        cuts(pdk).swap(one, two);
    };
    // The metals m3 to m5 alone, joined by capm_via, via3 and via4, in
    // that order: capm_via, which joins the plate up to m4 as via3 joins
    // m3, is listed bottom up before via3 as well as after it, and m3 still
    // stands below m4.
    let plate_first = |pdk: &mut Pdk| {
        let layout = pdk.layout.get_or_insert_default();
        layout
            .metals
            .retain(|m| ["m3", "m4", "m5"].contains(&m.as_str()));
        let mut kept = Vec::new();
        for name in ["capm_via", "via3", "via4"] {
            let at = layout.cuts.iter().position(|c| c.name == name).unwrap();
            kept.push(layout.cuts.remove(at));
        }
        layout.cuts = kept;
    };
    let tech = sky130_varied(&plate_first).expect("capm_via before via3");
    assert_eq!(tech.conductors(), ["m3", "m4", "m5"]);
    assert_eq!(tech.wires(), ["m3", "m4", "m5", "capm"]);
    let bottom_up = |what: &str, vary: &dyn Fn(&mut Pdk)| {
        let tech = sky130_varied(vary).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(
            tech.conductors(),
            ["li", "m1", "m2", "m3", "m4", "m5"],
            "{what}"
        );
        assert_eq!(
            tech.wires(),
            ["li", "m1", "m2", "m3", "m4", "m5", "capm"],
            "{what}"
        );
    };
    bottom_up("via1 and via2 swapped", &swapped);
    bottom_up("via2 first", &first("via2"));
}

#[test]
fn a_descriptor_on_which_a_via_or_a_reader_would_go_wrong_unsaid_is_refused() {
    let refused = |vary: &dyn Fn(&mut Pdk)| sky130_varied(vary).err();
    // No cut joins li from above, and it is no metal: mcon's li pad would
    // go undrawn.
    assert_eq!(
        refused(&|pdk| cuts(pdk).retain(|c| c.name != "contact")),
        Some(Error::Rules(
            "sky130A's cut mcon joins li from below, which no cut joins from above and which \
             is no metal, diffusion, tap, poly, capacitor's top plate or resistor's head: a via \
             from it would draw no pad on it"
                .into()
        ))
    );
    // Nor a capacitor's top plate once no capacitor names it.
    assert!(
        refused(&|pdk| pdk.layout.get_or_insert_default().capacitors.clear())
            .is_some_and(|e| e.to_string().contains("capm_via joins capm from below"))
    );
    // A resistor's head of a layer of its own, which its contacts join
    // from below, as the resistor draws it, but no other layer there.
    let head = |named: bool| {
        move |pdk: &mut Pdk| {
            cut_named(pdk, "contact").below.push("reshead".into());
            if named {
                pdk.layout.get_or_insert_default().resistors[0].head = "reshead".into();
            }
        }
    };
    let headed = sky130_varied(&head(true)).expect("a resistor's head");
    assert_eq!(headed.conductors(), ["li", "m1", "m2", "m3", "m4", "m5"]);
    assert!(
        refused(&head(false))
            .is_some_and(|e| e.to_string().contains("contact joins reshead from below"))
    );
    // A metal that no cut joins, which the checks of conductors would
    // pass over.
    assert_eq!(
        refused(&|pdk| cuts(pdk).retain(|c| c.name != "via4")),
        Some(Error::Rules(
            "sky130A's metal m5 is joined by no cut: it would be no conductor, which the checks \
             of conductors pass over"
                .into()
        ))
    );
    // A cut that joins m1 as well as m2 up to m3, with via1: m1's next
    // conductor up would be m2 or m3.
    assert_eq!(
        refused(&|pdk| cut_named(pdk, "via2").below.push("m1".into())),
        Some(Error::Rules(
            "sky130A's cuts via1 and via2 both join m1 from below: one cut alone may, as a via's \
             cuts are found from its lower layer and the conductors make one chain"
                .into()
        ))
    );
    // Nor two cuts from m1 up to m2 alike: a via would take the first
    // listed, whichever its cuts' regions or points name.
    assert!(
        refused(&|pdk| {
            let mut alt = cut_named(pdk, "via1").clone();
            alt.name = "via1_alt".into();
            cuts(pdk).insert(0, alt);
        })
        .is_some_and(|e| e
            .to_string()
            .contains("cuts via1_alt and via1 both join m1 from below"))
    );
    // Nor a layer that is no conductor: a via from the plate up to m4
    // would take via4 or capm_via by their order.
    assert!(
        refused(&|pdk| cut_named(pdk, "via4").below.push("capm".into()))
            .is_some_and(|e| e.to_string().contains("both join capm from below"))
    );
    // Metals out of the conductors' order: a via from m1 up to m3, which
    // crosses m2, would reach m1 and m3 alone by the metals.
    assert_eq!(
        refused(&|pdk| pdk.layout.get_or_insert_default().metals.swap(1, 2)),
        Some(Error::Rules(
            "sky130A's metals, m1, m3, m2, m4, m5, aren't its conductors one after another, li, \
             m1, m2, m3, m4, m5: the routing reads the layers between two metals from them"
                .into()
        ))
    );
    // The same without via1: m2 would stand above m1 in the conductors with
    // no cut between them.
    assert_eq!(
        refused(&|pdk| {
            cuts(pdk).retain(|c| c.name != "via1");
            cut_named(pdk, "via2").below.push("m1".into());
        }),
        Some(Error::Rules(
            "sky130A's cuts don't join its conductors in one chain, each to the next one up: no \
             cut joins a conductor up to li or m2, each of which would stand at the bottom"
                .into()
        ))
    );
    // A cut from m5 back down to m1, with li below them all and without.
    let back = |pdk: &mut Pdk| {
        cuts(pdk).push(pdk_rust_proto::ledare::Cut {
            name: "back".into(),
            below: vec!["m5".into()],
            above: "m1".into(),
            ..Default::default()
        });
    };
    assert!(refused(&back).is_some_and(|e| e.to_string().ends_with(
        "in one chain, each to the next one up: \
                 they loop back to m1"
    )));
    // Two layers that cuts join up to each other alone, beside the chain
    // from li up.
    let apart = |pdk: &mut Pdk| {
        for (name, below, above) in [("xy", "mx", "my"), ("yx", "my", "mx")] {
            cuts(pdk).push(pdk_rust_proto::ledare::Cut {
                name: name.into(),
                below: vec![below.into()],
                above: above.into(),
                ..Default::default()
            });
        }
    };
    assert!(refused(&apart).is_some_and(|e| {
        e.to_string()
            .ends_with("my, mx stand off the chain from li up")
    }));
    let routing = ["via1", "via2", "via3", "via4", "back"];
    assert!(
        refused(&|pdk| {
            back(pdk);
            cuts(pdk).retain(|c| routing.contains(&c.name.as_str()));
        })
        .is_some_and(|e| e
            .to_string()
            .ends_with("every one is joined up to from another, in a loop"))
    );
}

#[test]
fn a_step_s_wider_gate_region_is_lengthened_by_the_step_percent() {
    // gf180mcuD's 10 % (DFM.11), rounded up to the grid, 440 to 485 nm;
    // at the least where a layout keeps the rows' figures; none on
    // sky130A, which gives no step percent.
    let gf180 = tech("gf180mcuD");
    assert_eq!(gf180.relaxed_step_end(440, LeastRows::default()), Ok(485));
    let kept = LeastRows::of(["poly", "diff"]);
    assert_eq!(gf180.relaxed_step_end(440, kept), Ok(440));
    let sky130 = tech("sky130A");
    assert_eq!(sky130.relaxed_step_end(440, LeastRows::default()), Ok(440));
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
fn division_floors_at_every_sign() {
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
fn an_entry_that_names_more_wins_and_a_tie_gives_none() {
    let limit = |below: &str, ma: f64| CurrentLimit {
        layer: "contact".to_string(),
        below: below.to_string(),
        unidirectional: milliamperes(ma, PER_CUT).into(),
        ..Default::default()
    };
    let limits = [limit("", 1.0), limit("poly", 2.0)];
    let found = |below: &str| {
        entry(limits.iter(), |l| [l.below.as_str(), ""], below, "")
            .map(|l| quantity::value_in(&l.unidirectional, PER_CUT).expect("in mA"))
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
fn the_well_space_checks_base_then_each_combination_and_keeps_errors() {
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

/// A current limit of `ma` in `unit`.
fn milliamperes(ma: f64, unit: &str) -> Option<Quantity> {
    Some(Quantity {
        value: Some(ma),
        unit: Some(unit.to_string()),
        ..Default::default()
    })
}

/// gf180mcuD's descriptor with its first column's first limit, m1's, a
/// wire's, given as `unidirectional`.
fn with_m1_limit(unidirectional: Option<Quantity>) -> Result<Tech> {
    let mut pdk = descriptor("gf180mcuD");
    let hazard = pdk
        .signoff
        .get_or_insert_default()
        .electromigration
        .get_or_insert_default();
    let Some(electromigration::Answer::Limits(limits)) = &mut hazard.answer else {
        panic!("gf180mcuD gives electromigration limits");
    };
    let first = &mut limits.columns[0].limits[0];
    assert_eq!(first.layer, "m1");
    first.unidirectional = unidirectional.into();
    Tech::new(pdk)
}

#[test]
fn a_limit_is_read_in_the_unit_of_its_layers_kind() {
    let tech = Tech::new(descriptor("gf180mcuD")).expect("it has layout rules");
    // As the file states them: m1's per um of its width, via1's per cut.
    assert_eq!(tech.current_limit("m1", 25.0, ""), Ok(2.09));
    assert_eq!(tech.current_limit("via1", 25.0, ""), Ok(0.58));
    assert_eq!(tech.limit_column(100.0), Ok(1));
    // Another unit of the same dimension converts.
    let tech = with_m1_limit(milliamperes(2090.0, "uA/um")).expect("a current per length");
    let found = tech.current_limit("m1", 25.0, "").expect("a limit");
    assert!((found - 2.09).abs() < 1e-12, "{found}");
}

#[test]
fn a_limit_of_the_other_kinds_dimension_or_without_its_unit_is_refused() {
    for (figure, wrong) in [
        (milliamperes(2.09, "mA"), "doesn't convert"),
        (
            Some(Quantity {
                value: Some(2.09),
                ..Default::default()
            }),
            "without its unit",
        ),
        (None, "without its value"),
    ] {
        let Err(Error::Rules(message)) = with_m1_limit(figure) else {
            panic!("a wire's limit in mA, or a part of one, is refused");
        };
        assert!(
            message.starts_with(
                "gf180mcuD's descriptor's m1's unidirectional limit at 85 °C, in mA/um: "
            ),
            "{message}"
        );
        assert!(message.contains(wrong), "{message}");
    }
}

// tech_test.py's cases of the `Tech` methods that only it called through
// tech.py, ported (F-1c) before F-2 deleted those methods and their
// bindings: `stack`, `connects`, `relaxed_width`, `end_pad_reach`,
// `end_room_growth`, `is_conductor`, `tap_limits`, `holds_matched_cuts`,
// `current_limit`, `gives` and `reversing_limit`, with the Python's figures
// and words. Where a case asserted other methods too, which tech.py keeps,
// those assertions stay in tech_test.py.

/// That `found` is refused in exactly `words`, which hold what
/// `assertRaisesRegex` searched for.
fn refused<T: std::fmt::Debug>(found: Result<T>, words: &str) {
    match found {
        Err(Error::Rules(message)) => assert_eq!(message, words),
        other => panic!("{other:?} isn't refused in {words:?}"),
    }
}

/// The names of the cuts from `bottom` up to `top`, as tech_test.py's
/// `names` gave them of `Tech.stack`.
fn stack_names(tech: &Tech, bottom: &str, top: &str) -> Result<Vec<String>> {
    let cuts = &tech.pdk().layout.cuts;
    Ok((tech.stack(bottom, top)?.into_iter())
        .map(|i| cuts[i].name.clone())
        .collect())
}

/// tech_test.py's `_TOY`, as far as the ported cases read it: its name,
/// its grid, its layers and cuts, and its electromigration limits. Its
/// layers' and rules' figures, which only the cases that stay read, it
/// leaves out.
fn toy() -> Tech {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::CurrentLimits;
    let layers = ["contact", "diff", "m1", "m2", "poly", "via1"].map(|name| Layer {
        name: name.to_string(),
        ..Default::default()
    });
    let cut = |name: &str, below: &[&str], above: &str| Cut {
        name: name.to_string(),
        below: below.iter().map(|b| b.to_string()).collect(),
        above: above.to_string(),
        ..Default::default()
    };
    let limit = |layer: &str,
                 below: &str,
                 unidirectional: Option<Quantity>,
                 bidirectional: Option<Quantity>| CurrentLimit {
        layer: layer.to_string(),
        below: below.to_string(),
        unidirectional: unidirectional.into(),
        bidirectional: bidirectional.into(),
        ..Default::default()
    };
    let column = |celsius: f64, limits: Vec<CurrentLimit>| CurrentLimits {
        temperature: MessageField::some(Quantity {
            value: Some(celsius),
            unit: Some("degC".to_string()),
            ..Default::default()
        }),
        limits,
        ..Default::default()
    };
    let mut pdk = Pdk {
        name: "toy".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: layers.to_vec(),
            cuts: vec![
                cut("contact", &["diff", "poly"], "m1"),
                cut("via1", &["m1"], "m2"),
            ],
            metals: vec!["m1".into(), "m2".into()],
            ..Default::default()
        }),
        ..Default::default()
    };
    let rules = ElectromigrationRules {
        columns: vec![
            column(
                100.0,
                vec![
                    limit(
                        "m1",
                        "",
                        milliamperes(1.0, "mA/um"),
                        milliamperes(1.5, "mA/um"),
                    ),
                    limit("contact", "poly", milliamperes(0.1, "mA"), None),
                    limit("contact", "", milliamperes(0.2, "mA"), None),
                    limit("contact", "", milliamperes(0.3, "mA"), None),
                ],
            ),
            column(
                50.0,
                vec![limit(
                    "m1",
                    "",
                    milliamperes(2.0, "mA/um"),
                    milliamperes(3.0, "mA/um"),
                )],
            ),
        ],
        unlimited: vec!["m2".into()],
        ..Default::default()
    };
    let hazard = (pdk.signoff.get_or_insert_default())
        .electromigration
        .get_or_insert_default();
    hazard.answer = Some(electromigration::Answer::Limits(Box::new(rules)));
    hazard.source = "a test's".into();
    Tech::new(pdk).expect("the toy's rules")
}

#[test]
fn the_stack_of_cuts_from_a_conductor_up() {
    // tech_test.py's PdkTest.test_stack_of_cuts.
    let (gf180, sky130) = (tech("gf180mcuD"), tech("sky130A"));
    let names =
        |tech: &Tech, bottom: &str, top: &str| stack_names(tech, bottom, top).expect("a stack");
    assert_eq!(names(&gf180, "diff", "m2"), ["contact", "via1"]);
    assert_eq!(names(&sky130, "diff", "m2"), ["contact", "mcon", "via1"]);
    assert_eq!(names(&sky130, "poly", "li"), ["contact"]);
    assert_eq!(names(&sky130, "li", "m1"), ["mcon"]);
    assert_eq!(names(&gf180, "m2", "m5"), ["via2", "via3", "via4"]);
    assert_eq!(names(&gf180, "m3", "m3"), Vec::<String>::new());
    refused(
        stack_names(&gf180, "m3", "m1"),
        "gf180mcuD has no way from m3 up to m1",
    );
}

#[test]
fn the_conductors_that_a_cut_joins() {
    // tech_test.py's PdkTest.test_connects.
    let (gf180, sky130) = (tech("gf180mcuD"), tech("sky130A"));
    assert_eq!(
        sky130.connects("contact"),
        Ok(vec!["diff", "tap", "poly", "li"])
    );
    assert_eq!(sky130.connects("mcon"), Ok(vec!["li", "m1"]));
    assert_eq!(
        gf180.connects("contact"),
        Ok(vec!["diff", "tap", "poly", "m1"])
    );
    assert_eq!(gf180.connects("via4"), Ok(vec!["m4", "m5"]));
    refused(gf180.connects("mcon"), "gf180mcuD has no cut layer 'mcon'");
}

#[test]
fn relaxed_widths_are_the_least_increased_by_the_percent_rounded_up() {
    // tech_test.py's PdkTest.test_relaxed_widths: gf180mcuD's 10 % of a
    // metal's least width, the increase rounded up to the 5 nm grid; none
    // off the metals, nor on sky130A.
    let (gf180, sky130) = (tech("gf180mcuD"), tech("sky130A"));
    for (layer, least, increase) in [("m1", 230, 25), ("m3", 280, 30), ("m5", 440, 45)] {
        assert_eq!(gf180.width(layer), Ok(least), "{layer}");
        assert_eq!(
            gf180.relaxed_width(layer),
            Ok(Some(least + increase)),
            "{layer}"
        );
    }
    assert_eq!(gf180.relaxed_width("poly"), Ok(None));
    assert_eq!(sky130.relaxed_width("m3"), Ok(None));
}

#[test]
fn an_end_pad_reaches_the_cuts_end_enclosure() {
    // tech_test.py's PdkTest.test_end_pad_reach.
    let (gf180, sky130) = (tech("gf180mcuD"), tech("sky130A"));
    // The descriptor's end enclosure of Via1 by Metal1 and by Metal2, 60
    // nm (V1.3c and V1.3d; V*.4b and V*.4c), which the Python read as
    // `enclosure(layer, "via1").ends`: a figure apart from the code under
    // test, since F-1c's review.
    for layer in ["m1", "m2"] {
        assert_eq!(gf180.end_pad_reach(layer, "via1"), Ok(Some(60)), "{layer}");
        // And the enclosure that the Python compared it with (F-2a's review).
        let ends = gf180.enclosure(layer, "via1").expect("an enclosure").ends;
        assert_eq!(ends, 60, "{layer}");
    }
    assert_eq!(gf180.end_pad_reach("m1", "contact"), Ok(None));
    assert_eq!(gf180.end_pad_reach("m3", "via1"), Ok(None));
    for cut in &sky130.pdk().layout.cuts {
        for layer in sky130.connects(&cut.name).expect("its conductors") {
            assert_eq!(sky130.end_pad_reach(layer, &cut.name), Ok(None), "{layer}");
        }
    }
}

#[test]
fn an_end_room_grows_by_half_the_relaxed_widths_increase() {
    // tech_test.py's PdkTest.test_end_room_growth: rounded up to the grid,
    // 15 nm on gf180mcuD's m2 to m4, and 25 nm on its m5; none on sky130A.
    // And on its m1, whose 25 nm increase grows its room by 15 nm, so that
    // draw_test.py's
    // LoweringTest.test_an_end_room_past_64_bits_ends_as_the_pythons_overflow
    // names m1, the first of m1 to m4 whose room grows.
    let (gf180, sky130) = (tech("gf180mcuD"), tech("sky130A"));
    for (layer, increase, growth) in [
        ("m1", 25, 15),
        ("m2", 30, 15),
        ("m3", 30, 15),
        ("m4", 30, 15),
        ("m5", 45, 25),
    ] {
        let relaxed = gf180
            .relaxed_width(layer)
            .expect("a width")
            .expect("relaxed");
        assert_eq!(
            relaxed - gf180.width(layer).expect("a width"),
            increase,
            "{layer}"
        );
        assert_eq!(gf180.end_room_growth(layer), Ok(growth), "{layer}");
    }
    assert_eq!(sky130.end_room_growth("m2"), Ok(0));
}

#[test]
fn the_end_pad_guideline_pads_these_conductors_at_a_cut() {
    // tech_test.py's PdkTest.test_end_pad_layers, ported (deletion G)
    // before G deleted tech.py's `end_pad_layers` and its binding, which
    // only it called: gf180mcuD's DMF.5 pads poly at a contact, not m1 or
    // diffusion, and both metals at a via; sky130A asks for none.
    let (gf180, sky130) = (tech("gf180mcuD"), tech("sky130A"));
    let layers = |tech: &Tech, cut: &str| {
        (tech.end_pad_layers(cut))
            .expect("the cut's layers")
            .to_vec()
    };
    assert_eq!(layers(&gf180, "contact"), ["poly"]);
    assert_eq!(layers(&gf180, "via1"), ["m1", "m2"]);
    assert_eq!(layers(&gf180, "via4"), ["m4", "m5"]);
    for cut in &sky130.pdk().layout.cuts {
        assert_eq!(
            layers(&sky130, &cut.name),
            Vec::<String>::new(),
            "{}",
            cut.name
        );
    }
}

#[test]
fn the_conductors_are_the_layers_that_cuts_join() {
    // tech_test.py's PdkTest.test_kinds_of_layers, of `is_conductor`.
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        for layer in ["diff", "tap", "poly", "m1", "m5"] {
            assert!(tech.is_conductor(layer), "{pdk} {layer}");
        }
        for layer in ["contact", "via1", "via4", "nwell", "nplus", "pplus", "npc"] {
            assert!(!tech.is_conductor(layer), "{pdk} {layer}");
        }
    }
    assert!(tech("sky130A").is_conductor("li"));
    assert!(!tech("gf180mcuD").is_conductor("li"));
}

#[test]
fn gf180mcuds_current_limits_by_temperature() {
    // tech_test.py's PdkTest.test_current_limits: the design manual's
    // tables 14.3 and 14.4 at 125 and 110 C, per um of drawn width and per
    // cut; a temperature takes the coolest column at or above it.
    let gf180 = tech("gf180mcuD");
    let limit = |layer: &str, celsius: f64, below: &str| gf180.current_limit(layer, celsius, below);
    assert_eq!(limit("m1", 125.0, ""), Ok(0.67));
    assert_eq!(limit("m4", 125.0, ""), Ok(0.67));
    assert_eq!(limit("m5", 125.0, ""), Ok(1.5));
    assert_eq!(limit("contact", 125.0, "diff"), Ok(0.18));
    assert_eq!(limit("contact", 125.0, "tap"), Ok(0.18));
    assert_eq!(limit("contact", 125.0, "poly"), Ok(0.14));
    assert_eq!(limit("via2", 125.0, ""), Ok(0.18));
    assert_eq!(limit("capm_via", 125.0, ""), Ok(0.18));
    assert_eq!(limit("m3", 110.0, ""), Ok(1.0));
    assert_eq!(limit("via1", 110.0, ""), Ok(0.28));
    let bidirectional = Reversing::Bidirectional;
    assert_eq!(
        gf180.reversing_limit("m2", 125.0, bidirectional, ""),
        Ok(1.0)
    );
    assert_eq!(
        gf180.reversing_limit("via1", 110.0, bidirectional, ""),
        Ok(0.42)
    );
    assert_eq!(
        gf180.reversing_limit("contact", 125.0, bidirectional, "poly"),
        Ok(0.21)
    );
    assert_eq!(gf180.gives("m5", 125.0, bidirectional, ""), Ok(true));
    assert_eq!(gf180.gives("m1", 125.0, Reversing::Rms, ""), Ok(false));
    refused(
        gf180.reversing_limit("m1", 125.0, Reversing::Rms, ""),
        "gf180mcuD's electromigration limits at 125 °C give no rms figure of m1",
    );
    assert_eq!(limit("m1", 111.0, ""), Ok(0.67));
    assert_eq!(limit("m1", 100.0, ""), Ok(1.0));
    assert_eq!(limit("m1", 27.0, ""), Ok(2.09));
    refused(
        limit("m1", 130.0, ""),
        "no source covers gf180mcuD at 130 °C: its electromigration limits are tabulated at \
         85, 110, 125 °C, and a limit is never extrapolated",
    );
    refused(
        limit("capm", 125.0, ""),
        "gf180mcuD limits no current of capm: it is unlimited",
    );
}

#[test]
fn sky130as_current_limits_at_its_one_column() {
    // tech_test.py's PdkTest.test_sky130_current_limits: the standard
    // cells' tech LEF at 90 C, its only column, with the metals' RMS
    // figures and no bidirectional one; li unlimited; no limits hotter.
    let sky130 = tech("sky130A");
    let limit = |layer: &str, celsius: f64| sky130.current_limit(layer, celsius, "");
    for (layer, figure) in [
        ("m1", 2.8),
        ("m2", 2.8),
        ("m3", 6.8),
        ("m4", 6.8),
        ("m5", 10.17),
        ("mcon", 0.36),
        ("via1", 0.29),
        ("via2", 0.48),
        ("via3", 0.48),
        ("via4", 2.49),
        ("capm_via", 0.48),
    ] {
        assert_eq!(limit(layer, 90.0), Ok(figure), "{layer}");
    }
    assert_eq!(limit("m1", 27.0), Ok(2.8));
    assert_eq!(
        sky130.reversing_limit("m1", 90.0, Reversing::Rms, ""),
        Ok(6.1)
    );
    assert_eq!(
        sky130.reversing_limit("m5", 90.0, Reversing::Rms, ""),
        Ok(22.34)
    );
    assert_eq!(sky130.gives("via1", 90.0, Reversing::Rms, ""), Ok(false));
    assert_eq!(
        sky130.gives("m3", 90.0, Reversing::Bidirectional, ""),
        Ok(false)
    );
    // A figure that the descriptor doesn't give, 0, is no limit.
    refused(
        sky130.reversing_limit("m3", 90.0, Reversing::Bidirectional, ""),
        "sky130A's electromigration limits at 90 °C give no bidirectional figure of m3",
    );
    refused(
        sky130.reversing_limit("via1", 90.0, Reversing::Rms, ""),
        "sky130A's electromigration limits at 90 °C give no rms figure of via1",
    );
    refused(
        limit("li", 90.0),
        "sky130A limits no current of li: it is unlimited",
    );
    refused(
        limit("m1", 125.0),
        "no source covers sky130A at 125 °C: its electromigration limits are tabulated at 90 °C, \
         and a limit is never extrapolated",
    );
}

#[test]
fn a_descriptor_without_limits_gives_no_current_limit() {
    // tech_test.py's PdkTest.test_a_descriptor_without_limits.
    use pdk_rust_proto::ledare::Unchecked;
    let mut pdk = descriptor("sky130A");
    let hazard = (pdk.signoff.get_or_insert_default())
        .electromigration
        .get_or_insert_default();
    hazard.answer = Some(electromigration::Answer::Unchecked(Box::new(Unchecked {
        reason: "a test's".into(),
        ..Default::default()
    })));
    let tech = Tech::new(pdk).expect("it has layout rules");
    refused(
        tech.current_limit("m1", 90.0, ""),
        "sky130A's descriptor gives no electromigration limits",
    );
}

#[test]
fn a_toys_missing_way_up_its_conductors_and_their_current_limits() {
    // tech_test.py's ErrorTest.test_missing_layers, of `stack`;
    // ErrorTest.test_conductors, of `connects` and `is_conductor`; and
    // ErrorTest.test_current_limits_by_temperature_and_conductor: a
    // contact's entry for its conductor, else the one for any.
    let toy = toy();
    refused(
        stack_names(&toy, "diff", "m3"),
        "toy has no way from diff up to m3",
    );
    assert_eq!(toy.connects("contact"), Ok(vec!["diff", "poly", "m1"]));
    assert!(toy.is_conductor("poly"));
    assert!(!toy.is_conductor("via1"));
    assert_eq!(toy.current_limit("m1", 50.0, ""), Ok(2.0));
    assert_eq!(toy.current_limit("m1", 60.0, ""), Ok(1.0));
    assert_eq!(
        toy.reversing_limit("m1", 60.0, Reversing::Bidirectional, ""),
        Ok(1.5)
    );
    assert_eq!(toy.gives("m1", 60.0, Reversing::Rms, ""), Ok(false));
    assert_eq!(toy.current_limit("contact", 60.0, "poly"), Ok(0.1));
    refused(
        toy.gives("m2", 60.0, Reversing::Rms, ""),
        "toy limits no current of m2: it is unlimited",
    );
    refused(
        toy.current_limit("contact", 60.0, "diff"),
        "toy's electromigration limits at 100 °C give no one limit of contact on diff",
    );
    refused(
        toy.current_limit("contact", 40.0, "poly"),
        "toy's electromigration limits at 50 °C give no one limit of contact on poly",
    );
    refused(
        toy.current_limit("m2", 60.0, ""),
        "toy limits no current of m2: it is unlimited",
    );
    refused(
        toy.current_limit("m1", 101.0, ""),
        "no source covers toy at 101 °C: its electromigration limits are tabulated at 50, 100 °C, and a \
         limit is never extrapolated",
    );
}

#[test]
fn a_toys_tap_limits_by_the_steps_that_a_wider_space_reaches() {
    // tech_test.py's
    // ErrorTest.test_tap_limits_by_the_steps_that_a_wider_space_reaches, on
    // the toy's tap rules: a flat 30 um, and 15 um that a space of 1 um to
    // an n-well within 30 um takes to 20; at the space, and at each wider
    // one at which a step allows more. Its second half, of two rules of
    // several steps, is the_well_space_checks_base_then_each_combination_and_keeps_errors.
    let toy = tap_rules(vec![
        rule(0, &[(0, 30_000)]),
        rule(30_000, &[(0, 15_000), (1000, 20_000)]),
        TapRule {
            device_class: "thick_oxide".to_string(),
            ..Default::default()
        },
    ]);
    for (space, limits) in [
        (0.0, vec![(15_000, vec![]), (20_000, vec![(30_000, 1000)])]),
        (
            999.0,
            vec![(15_000, vec![]), (20_000, vec![(30_000, 1000)])],
        ),
        (1000.0, vec![(20_000, vec![])]),
        (f64::INFINITY, vec![(20_000, vec![])]),
    ] {
        let mut well_space = |_: i64| Ok::<f64, Infallible>(space);
        assert_eq!(
            toy.tap_limits("core", &mut well_space),
            Ok(limits),
            "{space}"
        );
    }
}

#[test]
fn every_descriptors_cuts_join_the_conductors_that_the_layout_looks_up() {
    // tech_test.py's DescriptorTest's checks of every descriptor through
    // `connects` and `holds_matched_cuts`: test_cuts (a contact joins
    // diffusion, poly and taps to its conductor; a cut's end pads are on
    // what it joins), test_rules_the_layout_code_looks_up (each cut's
    // enclosure by each conductor that it joins), test_matched_cut_rules
    // (both descriptors answer the matched cuts by their figures, each of a
    // conductor that its cut joins) and test_resistances (a contact joins
    // the node layers).
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        let mut contact = tech.connects("contact").expect("a contact");
        contact.pop();
        contact.sort();
        assert_eq!(contact, ["diff", "poly", "tap"], "{pdk}");
        for cut in &tech.pdk().layout.cuts {
            let joined = tech.connects(&cut.name).expect("its conductors");
            for layer in &cut.end_pad_layers {
                assert!(joined.contains(&layer.as_str()), "{pdk} {}", cut.name);
            }
            for layer in joined {
                assert!(
                    tech.enclosure(layer, &cut.name).is_ok(),
                    "{pdk} {}",
                    cut.name
                );
            }
        }
        assert_eq!(tech.holds_matched_cuts(), Ok(true), "{pdk}");
        let Some(matched_cuts::Answer::Limits(limits)) = &tech.pdk().signoff.matched_cuts.answer
        else {
            panic!("{pdk} answers the matched cuts by their figures");
        };
        assert!(!limits.enclosures.is_empty(), "{pdk}");
        for e in &limits.enclosures {
            let joined = tech.connects(&e.cut).expect("its conductors");
            assert!(joined.contains(&e.layer.as_str()), "{pdk} {}", e.cut);
        }
        let contact = tech.connects("contact").expect("a contact");
        for layer in NODE_LAYERS {
            assert!(contact.contains(&layer), "{pdk} {layer}");
        }
    }
}

#[test]
fn every_descriptors_steady_limit_is_no_more_than_a_reversing_ones() {
    // tech_test.py's DescriptorTest.test_electromigration_limits, of
    // `_check_limit`: in every column, a limit of every wire and cut of the
    // check's network that isn't unlimited, a contact's on each conductor
    // below it, and a steady current's no more than a reversing one's or
    // the RMS current's, where the source gives those.
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        let Some(electromigration::Answer::Limits(rules)) =
            &tech.pdk().signoff.electromigration.answer
        else {
            panic!("{pdk} gives electromigration limits");
        };
        let unlimited = tech.unlimited();
        let check = |layer: &str, celsius: f64, below: &str| {
            let steady = tech.current_limit(layer, celsius, below).expect("a limit");
            assert!(steady > 0.0, "{pdk} {layer} {below} at {celsius}");
            for figure in [Reversing::Bidirectional, Reversing::Rms] {
                if tech
                    .gives(layer, celsius, figure, below)
                    .expect("an answer")
                {
                    let reversing = (tech.reversing_limit(layer, celsius, figure, below))
                        .expect("a reversing limit");
                    assert!(steady <= reversing, "{pdk} {layer} {below} at {celsius}");
                }
            }
        };
        let mut checked = 0;
        for column in &rules.columns {
            assert_eq!(column.temperature.unit.as_deref(), Some("degC"), "{pdk}");
            let celsius = column.temperature.value.expect("a temperature");
            for layer in tech.wires() {
                if !unlimited.iter().any(|u| u == layer) {
                    check(layer, celsius, "");
                    checked += 1;
                }
            }
            for cut in &tech.pdk().layout.cuts {
                if unlimited.contains(&cut.name) {
                    continue;
                }
                for below in &cut.below {
                    check(&cut.name, celsius, below);
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "{pdk}");
    }
}

#[test]
fn the_inverter_rows_tap_limits_at_their_well_spaces() {
    // native_test.py's `_TAP_LIMITS`, since F-1c's review: what each
    // PDK's core rules allow the inverter rows of
    // NativeTest.test_what_moves_with_each_row, at their space to an n-well
    // as the rows place them at their least, 430 nm on gf180mcuD and 340 nm
    // on sky130A, at any reach: gf180mcuD's 15 um, which a space of 1 um
    // within 50 um takes to 20 um; sky130A's 6 um.
    for (pdk, space, limits, reaches) in [
        (
            "gf180mcuD",
            430.0,
            vec![(15_000, vec![]), (20_000, vec![(50_000, 1000)])],
            true,
        ),
        ("sky130A", 340.0, vec![(6_000, vec![])], false),
    ] {
        let mut asked = Vec::new();
        let mut well_space = |within: i64| {
            asked.push(within);
            Ok::<f64, Infallible>(space)
        };
        let found = tech(pdk).tap_limits("core", &mut well_space);
        assert_eq!(found, Ok(limits), "{pdk}");
        assert_eq!(!asked.is_empty(), reaches, "{pdk}");
        assert!(
            asked.iter().all(|&within| within == 50_000),
            "{pdk} {asked:?}"
        );
    }
}

#[test]
fn the_node_layers_are_diffusion_taps_and_poly() {
    // rows/placement_extension_test.py's `_core.node_layers()`, since F-2a:
    // the value that tech.py's `NODE_LAYERS` read through that binding
    // until F-2 deleted both, the conductors below every contact, in order.
    assert_eq!(NODE_LAYERS, ["diff", "tap", "poly"]);
}
