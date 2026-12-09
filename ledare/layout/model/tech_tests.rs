// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rules' own arithmetic and choices that tech_test.py, which tests
//! them through tech.py, can't reach: Python's formats and divisions, the
//! exact comparisons, the entries that tie, and the order in which the tap
//! distance asks for well spaces.

use std::convert::Infallible;

use buffa::Message;
use pdk_rust_proto::ledare::{
    CurrentLimit, DeviceClass, GdsLayer, Layer, LayerResistance, MarkerLayer, MarkerSpace,
    MosClassLayout, MosMarker, Pdk, Rule, TapDistances, TapRule, TapStep, tap_distance,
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

fn marker_layer(name: &str, gds_layer: i32, gds_datatype: i32, min_space_nm: i64) -> Layer {
    Layer {
        name: name.to_string(),
        gds: Some(GdsLayer {
            layer: gds_layer,
            datatype: gds_datatype,
            ..Default::default()
        })
        .into(),
        min_width_nm: 700,
        min_space_nm,
        ..Default::default()
    }
}

fn outside(layer: &str, space_nm: i64, rule: &str) -> MarkerSpace {
    MarkerSpace {
        layer: layer.to_string(),
        space_nm,
        rule: rule.to_string(),
        ..Default::default()
    }
}

fn dualgate_marker() -> MosMarker {
    MosMarker {
        layer: "dualgate".to_string(),
        diffusion_enclosure_nm: 240,
        poly_enclosure_nm: 400,
        outside: vec![
            outside("diff", 240, "DV.3"),
            outside("tap", 240, "DV.3"),
            outside("poly", 240, ""),
            outside("nwell", 240, ""),
        ],
        layers: vec![
            MarkerLayer {
                name: "diff".to_string(),
                min_width_nm: 300,
                min_space_nm: 360,
                ..Default::default()
            },
            MarkerLayer {
                name: "tap".to_string(),
                min_width_nm: 300,
                min_space_nm: 360,
                ..Default::default()
            },
            MarkerLayer {
                name: "poly".to_string(),
                min_width_nm: 200,
                ..Default::default()
            },
            MarkerLayer {
                name: "nwell".to_string(),
                min_space_nm: 1700,
                ..Default::default()
            },
        ],
        rules: vec![
            Rule {
                layer: "poly".to_string(),
                other: "diff".to_string(),
                space_nm: Some(300),
                ..Default::default()
            },
            Rule {
                layer: "poly".to_string(),
                other: "tap".to_string(),
                space_nm: Some(300),
                ..Default::default()
            },
            Rule {
                layer: "tap".to_string(),
                other: "diff".to_string(),
                space_nm: Some(360),
                ..Default::default()
            },
            Rule {
                layer: "diff".to_string(),
                other: "tap".to_string(),
                space_nm: Some(360),
                ..Default::default()
            },
            Rule {
                layer: "nwell".to_string(),
                other: "diff".to_string(),
                enclosure_nm: Some(600),
                space_nm: Some(600),
                ..Default::default()
            },
            Rule {
                layer: "nwell".to_string(),
                other: "tap".to_string(),
                enclosure_nm: Some(160),
                space_nm: Some(160),
                ..Default::default()
            },
        ],
        uncontacted_nm: 400,
        own_wells: true,
        cites: vec![
            "DV.6".to_string(),
            "DV.7".to_string(),
            "DV.8".to_string(),
            "PL.9".to_string(),
        ],
        ..Default::default()
    }
}

/// gf180mcuD's shipped descriptor, which carries `dualgate` (55/0) and
/// `thick_oxide` pointing at it (step 4 of proposals/done/mosfet_classes.md).
fn gf180_with_dualgate() -> Pdk {
    descriptor("gf180mcuD")
}

#[test]
fn gf180_ships_dualgate_as_the_proposal_states_it() {
    let pdk = descriptor("gf180mcuD");
    let layout = pdk.layout.as_option().expect("layout rules");
    let layer = layout
        .layers
        .iter()
        .find(|l| l.name == "dualgate")
        .expect("dualgate layer");
    assert_eq!(*layer, marker_layer("dualgate", 55, 0, 440));
    assert_eq!(layout.mos_markers, [dualgate_marker()]);
    assert_eq!(
        layout.mos_classes,
        [
            MosClassLayout {
                device_class: "core".to_string(),
                ..Default::default()
            },
            MosClassLayout {
                device_class: "thick_oxide".to_string(),
                markers: vec!["dualgate".to_string()],
                ..Default::default()
            },
        ]
    );
}

#[test]
fn gf180_dualgate_55_0_is_accepted_and_views_follow_markers() {
    // 55/0 appears in gf180mcuD's fill boundaries (DCF.6d / DPF.6d), which
    // keep fill away rather than drawing it, so it must be accepted.
    let base = Tech::new(gf180_with_dualgate()).expect("dualgate 55/0 is valid");
    assert!(base.markers().is_empty());
    assert!(base.is_mos_marker("dualgate"));
    assert!(!base.is_mos_marker("poly"));
    assert_eq!(base.uncontacted_nm(), 260);
    assert_eq!(base.drawable_mos_classes(), ["core", "thick_oxide"]);
    assert!(base.draws_mos_class("core"));
    assert!(base.draws_mos_class("thick_oxide"));
    assert_eq!(base.base_mos_class(), Some("core"));

    // core's view is the base rules.
    let core = base.of_class("core").expect("core view");
    assert!(core.markers().is_empty());
    assert_eq!(core.width("diff"), Ok(220));
    assert_eq!(core.space("diff", None), Ok(280));
    assert_eq!(core.space("poly", Some("diff")), Ok(100));
    assert_eq!(
        core.drawn_space("poly", Some("diff"), LeastRows::default()),
        Ok(110)
    );
    assert_eq!(core.extension("poly", "diff"), Ok(220));
    assert_eq!(core.space("nwell", None), Ok(1400));
    assert_eq!(core.uncontacted_nm(), 260);

    // thick_oxide's view (and under(["dualgate"])) reflects Dualgate's 6 V figures.
    for view in [
        base.of_class("thick_oxide").expect("thick_oxide view"),
        base.under(["dualgate"]).expect("dualgate view"),
    ] {
        assert_eq!(view.markers(), ["dualgate"]);
        assert_eq!(view.width("diff"), Ok(300));
        assert_eq!(view.space("diff", None), Ok(360));
        assert_eq!(view.width("tap"), Ok(300));
        assert_eq!(view.space("tap", None), Ok(360));
        assert_eq!(view.width("poly"), Ok(200));
        assert_eq!(view.space("poly", None), Ok(240));
        assert_eq!(view.width("nwell"), Ok(860));
        assert_eq!(view.space("nwell", None), Ok(1700));
        assert_eq!(view.space("poly", Some("diff")), Ok(300));
        assert_eq!(view.space("poly", Some("tap")), Ok(300));
        // Relaxed spaces apply the PDK's percentage to the view's figures.
        assert_eq!(
            view.drawn_space("poly", Some("diff"), LeastRows::default()),
            Ok(330)
        );
        assert_eq!(
            view.drawn_space("poly", Some("diff"), LeastRows::of(["poly"])),
            Ok(300)
        );
        assert_eq!(view.extension("poly", "diff"), Ok(220));
        assert_eq!(view.relaxed_end_cap(), Ok(Some(245)));
        assert_eq!(view.space("tap", Some("diff")), Ok(360));
        assert_eq!(view.space("diff", Some("tap")), Ok(360));
        assert_eq!(view.enclosure("nwell", "diff").map(|e| e.sides), Ok(600));
        assert_eq!(view.space("nwell", Some("diff")), Ok(600));
        assert_eq!(view.enclosure("nwell", "tap").map(|e| e.sides), Ok(160));
        assert_eq!(view.space("nwell", Some("tap")), Ok(160));
        assert_eq!(view.uncontacted_nm(), 400);
        // Base descriptor stays untouched behind the view.
        assert_eq!(view.pdk().source_drain.uncontacted_nm, 260);
        // under([]) returns the base view even when called on a marker view.
        let back = view.under([]).expect("empty marker view");
        assert!(back.markers().is_empty());
        assert_eq!(back.space("poly", Some("diff")), Ok(100));
        assert_eq!(back.uncontacted_nm(), 260);
    }

    // Unknown class and unknown marker are refused.
    assert!(base.of_class("unknown").is_err());
    assert!(base.under(["unknown"]).is_err());
}

#[test]
fn marker_space_resolves_gds_aliases_self_and_marker_pairs() {
    let mut pdk = gf180_with_dualgate();
    let layout = pdk.layout.get_or_insert_default();
    layout.layers.push(marker_layer("mark_b", 56, 0, 600));
    layout.layers.push(marker_layer("mark_c", 57, 0, 500));
    layout.mos_markers.push(MosMarker {
        layer: "mark_b".to_string(),
        outside: vec![
            outside("diff", 200, ""),
            outside("poly", 200, ""),
            outside("nwell", 200, ""),
        ],
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_c".to_string(),
        outside: vec![
            outside("diff", 200, ""),
            outside("poly", 200, ""),
            outside("nwell", 200, ""),
            // Explicit marker-to-marker space below max(440, 500) = 500.
            outside("dualgate", 380, "LV.9"),
        ],
        ..Default::default()
    });
    let tech = Tech::new(pdk).expect("three valid markers");

    // Own min_space_nm for same marker.
    assert_eq!(tech.marker_space("dualgate", "dualgate"), Ok(440));
    assert_eq!(tech.marker_space("mark_b", "mark_b"), Ok(600));

    // Another marker with no explicit outside space: max(min_space_nm).
    assert_eq!(tech.marker_space("dualgate", "mark_b"), Ok(600));
    assert_eq!(tech.marker_space("mark_b", "dualgate"), Ok(600));

    // Another marker with explicit outside space on either side: that figure.
    assert_eq!(tech.marker_space("dualgate", "mark_c"), Ok(380));
    assert_eq!(tech.marker_space("mark_c", "dualgate"), Ok(380));

    // GDS aliases: resistor shares 30/0 with poly; tap shares 22/0 with diff.
    assert_eq!(tech.marker_space("dualgate", "poly"), Ok(240));
    assert_eq!(tech.marker_space("dualgate", "resistor"), Ok(240));
    assert_eq!(tech.marker_space("mark_b", "diff"), Ok(200));
    assert_eq!(tech.marker_space("mark_b", "tap"), Ok(200));

    // Layer without outside space returns 0; unknown marker returns Err.
    assert_eq!(tech.marker_space("dualgate", "m1"), Ok(0));
    assert_eq!(tech.marker_space("dualgate", "nplus"), Ok(0));
    assert!(tech.marker_space("no_such_marker", "diff").is_err());
}

#[test]
fn combining_markers_takes_the_larger_and_normalizes_symmetric_spaces() {
    let mut pdk = gf180_with_dualgate();
    pdk.device_classes.push(DeviceClass {
        name: "combo".to_string(),
        ..Default::default()
    });
    let layout = pdk.layout.get_or_insert_default();
    layout.layers.push(marker_layer("extra", 56, 0, 500));
    layout.mos_markers.push(MosMarker {
        layer: "extra".to_string(),
        outside: vec![
            outside("diff", 240, ""),
            outside("poly", 240, ""),
            outside("nwell", 240, ""),
        ],
        layers: vec![MarkerLayer {
            name: "diff".to_string(),
            min_width_nm: 350,
            ..Default::default()
        }],
        rules: vec![
            // Larger extension_nm on poly-diff, smaller space_nm than dualgate's 300.
            Rule {
                layer: "poly".to_string(),
                other: "diff".to_string(),
                space_nm: Some(250),
                extension_nm: Some(260),
                ..Default::default()
            },
            // Only one direction given for diff-tap: both directions must reflect 420.
            Rule {
                layer: "diff".to_string(),
                other: "tap".to_string(),
                space_nm: Some(420),
                ..Default::default()
            },
        ],
        // Smaller than dualgate's 400: dualgate's 400 must win.
        uncontacted_nm: 320,
        ..Default::default()
    });
    layout.mos_classes.push(MosClassLayout {
        device_class: "combo".to_string(),
        markers: vec!["extra".to_string(), "dualgate".to_string()],
        ..Default::default()
    });

    let tech = Tech::new(pdk).expect("valid combined markers");
    let view = tech.of_class("combo").expect("combo view");
    assert_eq!(view.markers(), ["dualgate", "extra"]);
    assert_eq!(view.width("diff"), Ok(350));
    assert_eq!(view.space("diff", None), Ok(360));
    assert_eq!(view.space("poly", Some("diff")), Ok(300));
    assert_eq!(view.extension("poly", "diff"), Ok(260));
    assert_eq!(view.relaxed_end_cap(), Ok(Some(290)));
    assert_eq!(view.space("diff", Some("tap")), Ok(420));
    assert_eq!(view.space("tap", Some("diff")), Ok(420));
    assert_eq!(view.uncontacted_nm(), 400);

    // One-direction marker space override on a pair whose base rule is in the
    // reverse direction updates the base rule as well.
    let mut single_dir = gf180_with_dualgate();
    let dm = &mut single_dir.layout.get_or_insert_default().mos_markers[0];
    dm.rules = vec![Rule {
        layer: "diff".to_string(),
        other: "poly".to_string(),
        space_nm: Some(320),
        ..Default::default()
    }];
    let view = Tech::new(single_dir)
        .expect("reverse space direction")
        .under(["dualgate"])
        .expect("view");
    assert_eq!(view.space("poly", Some("diff")), Ok(320));
    assert_eq!(view.space("diff", Some("poly")), Ok(320));
    // Base extension_nm on ("poly", "diff") is preserved.
    assert_eq!(view.extension("poly", "diff"), Ok(220));
}

#[test]
fn drawable_mos_classes_reads_only_mos_classes_with_no_hardcoded_name() {
    let gf = tech("gf180mcuD");
    assert_eq!(gf.drawable_mos_classes(), ["core", "thick_oxide"]);
    assert!(gf.draws_mos_class("core"));
    assert!(gf.draws_mos_class("thick_oxide"));
    let sky = tech("sky130A");
    assert_eq!(sky.drawable_mos_classes(), ["core"]);
    assert!(sky.draws_mos_class("core"));
    assert!(!sky.draws_mos_class("thick_oxide"));

    // Descriptor whose unmarked class is named something other than "core".
    let mut renamed = descriptor("gf180mcuD");
    renamed.device_classes[0].name = "thin".to_string();
    renamed.layout.get_or_insert_default().mos_classes = vec![MosClassLayout {
        device_class: "thin".to_string(),
        ..Default::default()
    }];
    let t = Tech::new(renamed).expect("renamed unmarked class");
    assert_eq!(t.drawable_mos_classes(), ["thin"]);
    assert!(t.draws_mos_class("thin"));
    assert!(!t.draws_mos_class("core"));

    // Descriptor with no mos_classes entry draws none.
    let mut empty = descriptor("gf180mcuD");
    empty.layout.get_or_insert_default().mos_classes.clear();
    let t = Tech::new(empty).expect("no mos_classes");
    assert!(t.drawable_mos_classes().is_empty());
    assert!(!t.draws_mos_class("core"));
}

#[test]
fn mos_markers_and_classes_structural_checks_refuse_every_invalid_case() {
    let refused = |vary: &dyn Fn(&mut Pdk)| -> String {
        let mut pdk = gf180_with_dualgate();
        vary(&mut pdk);
        Tech::new(pdk)
            .err()
            .expect("expected Tech::new to refuse descriptor")
            .to_string()
    };

    // 1. mos_classes naming a class not in pdk.device_classes.
    assert!(
        refused(&|pdk| {
            pdk.layout
                .get_or_insert_default()
                .mos_classes
                .push(MosClassLayout {
                    device_class: "no_such_class".to_string(),
                    ..Default::default()
                });
        })
        .contains("unknown MOSFET class")
    );

    // 2. Duplicate mos_classes entry for the same class.
    assert!(
        refused(&|pdk| {
            pdk.layout
                .get_or_insert_default()
                .mos_classes
                .push(MosClassLayout {
                    device_class: "core".to_string(),
                    markers: vec!["dualgate".to_string()],
                    ..Default::default()
                });
        })
        .contains("more than once")
    );

    // 3. Two mos_classes entries with empty marker sets.
    assert!(
        refused(&|pdk| {
            pdk.device_classes.push(DeviceClass {
                name: "other_lv".to_string(),
                ..Default::default()
            });
            pdk.layout
                .get_or_insert_default()
                .mos_classes
                .push(MosClassLayout {
                    device_class: "other_lv".to_string(),
                    ..Default::default()
                });
        })
        .contains("same set of markers")
    );

    // 4. Two mos_classes entries with the same non-empty marker set in different orders.
    assert!(
        refused(&|pdk| {
            pdk.device_classes.push(DeviceClass {
                name: "c1".to_string(),
                ..Default::default()
            });
            pdk.device_classes.push(DeviceClass {
                name: "c2".to_string(),
                ..Default::default()
            });
            let layout = pdk.layout.get_or_insert_default();
            layout.layers.push(marker_layer("m2_mark", 56, 0, 400));
            layout.mos_markers.push(MosMarker {
                layer: "m2_mark".to_string(),
                outside: vec![
                    outside("diff", 240, ""),
                    outside("poly", 240, ""),
                    outside("nwell", 240, ""),
                ],
                ..Default::default()
            });
            layout.mos_classes.push(MosClassLayout {
                device_class: "c1".to_string(),
                markers: vec!["dualgate".to_string(), "m2_mark".to_string()],
                ..Default::default()
            });
            layout.mos_classes.push(MosClassLayout {
                device_class: "c2".to_string(),
                markers: vec!["m2_mark".to_string(), "dualgate".to_string()],
                ..Default::default()
            });
        })
        .contains("same set of markers")
    );

    // 5. mos_classes entry naming unknown marker, or duplicate marker within entry.
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_classes[1]
                .markers
                .push("missing_marker".to_string());
        })
        .contains("unknown marker")
    );
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_classes[1]
                .markers
                .push("dualgate".to_string());
        })
        .contains("more than once")
    );

    // 6. Duplicate mos_markers entry or marker layer not in layout.layers.
    assert!(
        refused(&|pdk| {
            pdk.layout
                .get_or_insert_default()
                .mos_markers
                .push(dualgate_marker());
        })
        .contains("more than once")
    );
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_markers[0].layer = "no_layer".to_string();
        })
        .contains("not in layout.layers")
    );

    // 7. Missing GDS mapping, out-of-range GDS, colliding drawing / pin / label GDS.
    assert!(
        refused(&|pdk| {
            let l = pdk
                .layout
                .get_or_insert_default()
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            l.gds = Default::default();
        })
        .contains("no GDS mapping")
    );
    assert!(
        refused(&|pdk| {
            let l = pdk
                .layout
                .get_or_insert_default()
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            l.gds = Some(GdsLayer {
                layer: 70_000,
                datatype: 0,
                ..Default::default()
            })
            .into();
        })
        .contains("out-of-range GDS mapping")
    );
    // Collides with another layer's drawing GDS (nwell 21/0).
    assert!(
        refused(&|pdk| {
            let l = pdk
                .layout
                .get_or_insert_default()
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            l.gds = Some(GdsLayer {
                layer: 21,
                datatype: 0,
                ..Default::default()
            })
            .into();
        })
        .contains("shares GDS 21/0")
    );
    // Collides with an unmapped layer emitting 0/0.
    assert!(
        refused(&|pdk| {
            let layout = pdk.layout.get_or_insert_default();
            layout.layers.push(Layer {
                name: "unmapped".to_string(),
                ..Default::default()
            });
            let l = layout
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            l.gds = Some(GdsLayer {
                layer: 0,
                datatype: 0,
                ..Default::default()
            })
            .into();
        })
        .contains("shares GDS 0/0")
    );
    // Collides with another layer's pin GDS (m1 pin 34/10).
    assert!(
        refused(&|pdk| {
            let l = pdk
                .layout
                .get_or_insert_default()
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            l.gds = Some(GdsLayer {
                layer: 34,
                datatype: 10,
                ..Default::default()
            })
            .into();
        })
        .contains("pin mapping")
    );
    // Collides with another layer's distinct label GDS (sky130A m1 label 68/5).
    {
        let mut sky = descriptor("sky130A");
        let layout = sky.layout.get_or_insert_default();
        layout.layers.push(marker_layer("hvi_test", 68, 5, 700));
        layout.mos_markers.push(MosMarker {
            layer: "hvi_test".to_string(),
            outside: vec![
                outside("diff", 100, ""),
                outside("tap", 100, ""),
                outside("poly", 100, ""),
                outside("nwell", 100, ""),
            ],
            ..Default::default()
        });
        assert!(
            Tech::new(sky)
                .err()
                .expect("label collision refused")
                .to_string()
                .contains("label mapping")
        );
    }

    // 8. Marker drawn by something else in the descriptor (passive marker, fill, etc.).
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().resistors[0]
                .markers
                .push(pdk_rust_proto::ledare::Marker {
                    layer: "dualgate".to_string(),
                    ..Default::default()
                });
        })
        .contains("already drawn by resistor")
    );
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().capacitors[0]
                .markers
                .push(pdk_rust_proto::ledare::Marker {
                    layer: "dualgate".to_string(),
                    ..Default::default()
                });
        })
        .contains("already drawn by capacitor")
    );
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().diodes[0].markers.push(
                pdk_rust_proto::ledare::Marker {
                    layer: "dualgate".to_string(),
                    ..Default::default()
                },
            );
        })
        .contains("already drawn by diode")
    );
    assert!(
        refused(&|pdk| {
            let l = pdk
                .layout
                .get_or_insert_default()
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            // COMP_Dummy fill layer GDS 22/4.
            l.gds = Some(GdsLayer {
                layer: 22,
                datatype: 4,
                ..Default::default()
            })
            .into();
        })
        .contains("already drawn by fill layer")
    );
    assert!(
        refused(&|pdk| {
            let l = pdk
                .layout
                .get_or_insert_default()
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            // Metal1_BLK fill mark GDS 34/5.
            l.gds = Some(GdsLayer {
                layer: 34,
                datatype: 5,
                ..Default::default()
            })
            .into();
        })
        .contains("already drawn by fill")
    );

    // 9. Marker layer min_space_nm <= 0.
    assert!(
        refused(&|pdk| {
            let l = pdk
                .layout
                .get_or_insert_default()
                .layers
                .iter_mut()
                .find(|l| l.name == "dualgate")
                .unwrap();
            l.min_space_nm = 0;
        })
        .contains("min_space_nm above 0")
    );

    // 10. Outside space coverage (checked by GDS layer).
    // On gf180mcuD, diff and tap share 22/0: dropping tap alone still succeeds!
    {
        let mut pdk = gf180_with_dualgate();
        pdk.layout.get_or_insert_default().mos_markers[0]
            .outside
            .retain(|o| o.layer != "tap");
        assert!(Tech::new(pdk).is_ok());
    }
    // Dropping both diff and tap on gf180mcuD fails.
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_markers[0]
                .outside
                .retain(|o| o.layer != "diff" && o.layer != "tap");
        })
        .contains("outside space for diff")
    );
    // Dropping poly or nwell fails.
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_markers[0]
                .outside
                .retain(|o| o.layer != "poly");
        })
        .contains("outside space for poly")
    );
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_markers[0]
                .outside
                .retain(|o| o.layer != "nwell");
        })
        .contains("keeps its PMOS in wells of their own (own_wells), so it must give a positive outside space for nwell")
    );
    // A marker without own wells shares wells with rows outside its runs, so
    // it needs no space to n-wells (proposals/done/mosfet_classes.md, step 6).
    {
        let mut pdk = gf180_with_dualgate();
        let marker = &mut pdk.layout.get_or_insert_default().mos_markers[0];
        marker.own_wells = false;
        marker.outside.retain(|o| o.layer != "nwell");
        assert!(Tech::new(pdk).is_ok());
    }
    // On sky130A, diff (65/20) and tap (65/44) are distinct GDS layers, so
    // omitting tap MUST fail.
    {
        let mut sky = descriptor("sky130A");
        let layout = sky.layout.get_or_insert_default();
        layout.layers.push(marker_layer("hvi_test", 75, 20, 700));
        layout.mos_markers.push(MosMarker {
            layer: "hvi_test".to_string(),
            outside: vec![
                outside("diff", 100, ""),
                outside("poly", 100, ""),
                outside("nwell", 100, ""),
            ],
            ..Default::default()
        });
        assert!(
            Tech::new(sky)
                .err()
                .expect("sky130A missing tap outside space refused")
                .to_string()
                .contains("outside space for tap")
        );
    }
    // Authoring an outside space through a GDS alias ("resistor" shares Poly2
    // 30/0 with "poly" on gf180mcuD) passes both the allowlist and coverage
    // checks and serves lookups by either name.
    {
        let mut pdk = gf180_with_dualgate();
        let outside_list = &mut pdk.layout.get_or_insert_default().mos_markers[0].outside;
        outside_list.retain(|o| o.layer != "poly");
        outside_list.push(outside("resistor", 240, ""));
        let tech = Tech::new(pdk).expect("GDS alias resistor covers poly outside space");
        assert_eq!(tech.marker_space("dualgate", "poly").unwrap(), 240);
        assert_eq!(tech.marker_space("dualgate", "resistor").unwrap(), 240);
    }

    // 11. Admitted fields allowlist rejections.
    // nwell min_width_nm is NOT admitted.
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_markers[0]
                .layers
                .iter_mut()
                .find(|l| l.name == "nwell")
                .unwrap()
                .min_width_nm = 1000;
        })
        .contains("nwell min_width_nm")
    );
    // Metals, cuts, and implants are NOT admitted in MarkerLayer.
    for unadmitted in ["m1", "contact", "nplus"] {
        assert!(
            refused(&|pdk| {
                pdk.layout.get_or_insert_default().mos_markers[0]
                    .layers
                    .push(MarkerLayer {
                        name: unadmitted.to_string(),
                        min_width_nm: 300,
                        ..Default::default()
                    });
            })
            .contains(&format!("layer '{unadmitted}'"))
        );
    }
    // end_enclosure_nm is NOT admitted.
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_markers[0]
                .rules
                .iter_mut()
                .find(|r| r.layer == "nwell" && r.other == "diff")
                .unwrap()
                .end_enclosure_nm = Some(700);
        })
        .contains("end_enclosure_nm")
    );
    // Unadmitted rule pairs / reversed directions.
    for bad_rule in [
        Rule {
            layer: "m1".to_string(),
            other: "m2".to_string(),
            space_nm: Some(300),
            ..Default::default()
        },
        Rule {
            layer: "poly".to_string(),
            other: "nwell".to_string(),
            space_nm: Some(300),
            ..Default::default()
        },
        Rule {
            layer: "diff".to_string(),
            other: "nwell".to_string(),
            enclosure_nm: Some(600),
            ..Default::default()
        },
        Rule {
            layer: "nplus".to_string(),
            other: "diff".to_string(),
            enclosure_nm: Some(300),
            ..Default::default()
        },
        Rule {
            layer: "diff".to_string(),
            other: "poly".to_string(),
            extension_nm: Some(250),
            ..Default::default()
        },
        Rule {
            layer: "poly".to_string(),
            other: "tap".to_string(),
            extension_nm: Some(250),
            ..Default::default()
        },
    ] {
        assert!(
            refused(&|pdk| {
                let rules = &mut pdk.layout.get_or_insert_default().mos_markers[0].rules;
                rules.clear();
                rules.push(bad_rule.clone());
            })
            .contains("may not change"),
            "expected allowlist rejection for {bad_rule:?}"
        );
    }
    // Outside space to unadmitted layers (metal, cut, implant, self).
    for unadmitted in ["m1", "contact", "nplus", "dualgate"] {
        assert!(
            refused(&|pdk| {
                pdk.layout.get_or_insert_default().mos_markers[0]
                    .outside
                    .push(outside(unadmitted, 240, ""));
            })
            .contains("may not give an outside space")
        );
    }

    // 12. Symmetric pair spaces that disagree must be refused.
    assert!(
        refused(&|pdk| {
            pdk.layout.get_or_insert_default().mos_markers[0]
                .rules
                .iter_mut()
                .find(|r| r.layer == "diff" && r.other == "tap")
                .unwrap()
                .space_nm = Some(380);
        })
        .contains("conflicting spaces")
    );

    // 13. Conflicting marker-to-marker outside spaces must be refused.
    assert!(
        refused(&|pdk| {
            let layout = pdk.layout.get_or_insert_default();
            layout.layers.push(marker_layer("mark_x", 56, 0, 440));
            layout.mos_markers[0]
                .outside
                .push(outside("mark_x", 380, ""));
            layout.mos_markers.push(MosMarker {
                layer: "mark_x".to_string(),
                outside: vec![
                    outside("diff", 240, ""),
                    outside("poly", 240, ""),
                    outside("nwell", 240, ""),
                    outside("dualgate", 400, ""),
                ],
                ..Default::default()
            });
        })
        .contains("conflicting outside spaces")
    );
}
