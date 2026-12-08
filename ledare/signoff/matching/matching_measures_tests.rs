// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::python_numbers::{Num, builtin_sum, in_words, three_digits};
use super::*;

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
        Devices::Mosfets,
        &members,
        &rules,
        &HashSet::new(),
        None,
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
        ..Sizes::default()
    };
    let held = |sizes: &Sizes| {
        measure(
            &measured,
            "",
            Devices::Mosfets,
            &members,
            &rules,
            &HashSet::new(),
            Some(sizes),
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
        Devices::Mosfets,
        &members,
        &rules,
        &HashSet::new(),
        None,
    );
    assert_eq!(found.failed.map(|f| f.error), Some(Raised::Assertion));
    let other = Sizes {
        multiple: 2.0,
        ..Sizes::default()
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

/// The same well's value is the units that don't lie where most do. Every
/// unit across an edge: none lies in a well or out, so all count. As many
/// in as out: one side's count. Three in one well, two in another, one in
/// none: the three are most.
/// Members, each its name and where its fingers lie.
type Lying<'a> = &'a [(&'a str, &'a [(Within, Option<i64>)])];

#[test]
fn same_well_counts_the_units_that_lie_unlike_most() {
    let lying = |members: Lying| {
        let mut fingers = Vec::new();
        let mut x = 0;
        for (name, places) in members {
            for &(well, region) in *places {
                let mut f = finger(
                    name,
                    rect(x, 0, x + 100, 1000),
                    rect(x - 100, 0, x + 200, 1000),
                    None,
                );
                (f.well, f.region) = (well, region);
                fingers.push(f);
                x += 1000;
            }
        }
        let measured = Measured::new(fingers, vec![], vec![], vec![], vec![], vec![], vec![]);
        let names: Vec<&str> = members.iter().map(|(name, _)| *name).collect();
        only(&measured_rules(&measured, &names, &[SAME_WELL])).clone()
    };
    let across = (Within::Across, None);
    let rule = lying(&[("MA", &[across]), ("MB", &[across])]);
    assert_eq!((rule.passed, rule.value), (false, 2.0));
    assert_eq!(
        rule.detail,
        "fingers across an n-well's edge: 1 of MA and 1 of MB"
    );
    let (a, out) = ((Within::In, Some(0)), (Within::Out, None));
    let tie = lying(&[("MA", &[a, out]), ("MB", &[out, a])]);
    assert_eq!((tie.passed, tie.value), (false, 2.0));
    let b = (Within::In, Some(5));
    let rule = lying(&[("MA", &[b, b, a]), ("MB", &[b, a, out])]);
    assert_eq!(rule.value, 3.0);
    assert_eq!(
        rule.detail,
        "fingers in 2 n-wells: 3 in one (2 of MA and 1 of MB), 2 in another (1 of MA and 1 of \
         MB); in no n-well: 1 of MB"
    );
}

/// A plate over which no metal layer lies measures no layer of the same
/// metal: Python's `parts[0]` of none raised an IndexError.
#[test]
fn the_same_metal_of_no_layer_raises_as_the_python() {
    let plate = |device: &str, x: i64| Unit {
        path: String::new(),
        device: device.to_string(),
        kind: Kind::Capacitor,
        body: rect(x, 0, x + 1000, 1000),
        direction: None,
        a_side: None,
        contacts: Vec::new(),
        well: Within::Out,
        region: None,
        over: Some(Vec::new()),
        dummy: false,
    };
    let measured = Measured::new(
        Vec::new(),
        vec![plate("C1", 0), plate("C2", 2000)],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let members = [member("C1"), member("C2")];
    let found = measure(
        &measured,
        "",
        Devices::Passives(Kind::Capacitor),
        &members,
        &[SAME_METAL.to_string()],
        &HashSet::new(),
        None,
    );
    assert_eq!(
        found.failed.map(|f| f.error),
        Some(Raised::Index("list index out of range"))
    );
}

/// Fingers at `xs`, by device, each a channel 500 nm long and 1 um wide
/// from (x, 0), 200 nm of diffusion each side; with `metal`, (layer,
/// rectangle, net) each, of the drawing "".
fn placed(xs: &[(&str, i64)], metal: &[(&str, Rect, &str)]) -> Measured {
    let fingers = (xs.iter())
        .map(|&(device, x)| {
            finger(
                device,
                rect(x, 0, x + 500, 1000),
                rect(x - 200, 0, x + 700, 1000),
                Some(Side::Left),
            )
        })
        .collect();
    let mut names = vec![String::new()];
    let mut layers: Vec<(String, Vec<Shape>)> = Vec::new();
    for &(layer, r, net) in metal {
        names.push(net.to_string());
        let shape = Shape {
            rect: r,
            net: (names.len() - 1) as u32,
            scope: 0,
        };
        match layers.iter_mut().find(|(l, _)| l == layer) {
            Some((_, shapes)) => shapes.push(shape),
            None => layers.push((layer.to_string(), vec![shape])),
        }
    }
    Measured::new(
        fingers,
        Vec::new(),
        layers,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        names,
    )
}

/// The verdict of `rule` of the group of M1 and M2 in `measured`.
fn verdict(measured: &Measured, rule: &str) -> bool {
    let found = measured_rules(measured, &["M1", "M2"], &[rule]);
    only(&found).passed
}

/// Each rule's limit holds, a nanometre either side: the distance's 20 um,
/// the common centroid's 10 nm, the interdigitation's 0.4 of the extent,
/// the compactness's 5 um gap, and the same metal's and the no unrelated
/// conductors' 1 % of the gate area.
#[test]
fn the_shared_rules_at_their_limits() {
    let distance: Vec<bool> = [19_999, 20_000, 20_001]
        .iter()
        .map(|gap| verdict(&placed(&[("M1", 0), ("M2", 500 + gap)], &[]), DISTANCE))
        .collect();
    assert_eq!(distance, [true, true, false]);
    let centroid: Vec<bool> = [-11, -10, 9, 10, 11]
        .iter()
        .map(|apart| {
            let found = placed(&[("M1", 0), ("M1", 3000), ("M2", 1500 + apart)], &[]);
            verdict(&found, COMMON_CENTROID)
        })
        .collect();
    assert_eq!(centroid, [false, true, true, true, false]);
    // M1's centroid at 5,250 nm, M2's 4 um from it, of an extent of 10 um.
    let interdigitated: Vec<bool> = [-1, 0, 1]
        .iter()
        .map(|step| {
            let found = placed(&[("M1", 0), ("M1", 10_000), ("M2", 9000 + step)], &[]);
            verdict(&found, INTERDIGITATION_RULE)
        })
        .collect();
    assert_eq!(interdigitated, [true, true, false]);
    let compact: Vec<bool> = [-1, 0, 1]
        .iter()
        .map(|step| verdict(&placed(&[("M1", 0), ("M2", 5500 + step)], &[]), COMPACTNESS))
        .collect();
    assert_eq!(compact, [true, true, false]);
    // Metal over M1's channel, 500 nm long: 5 nm of it is 1 %.
    for (layer, rule) in [("m1", SAME_METAL), ("m2", NO_UNRELATED)] {
        let found: Vec<bool> = [4, 5, 6]
            .iter()
            .map(|&width| {
                let metal = [(layer, rect(0, -100, width, 1100), "x")];
                verdict(&placed(&[("M1", 0), ("M2", 1000)], &metal), rule)
            })
            .collect();
        assert_eq!(found, [true, true, false], "{rule}");
    }
}

/// Case A default-spacing fixtures (`220 ~ 700 nm` ordinary and `220 ~ 830 nm`
/// butted, 1 `280 nm`-long finger per group, shared gate net, matched `220 nm`
/// device with unmatched wide neighbor): when channel-adjacent `narrow`
/// diffusion overlaps zero contacts, `contact_places` expands to connected
/// same-net diffusion and reports exact contact metrics:
/// - `220 ~ 700 nm` ordinary: `count = 1`, `offset = 240.0`, `widest = 220`,
///   nearest = farthest gap = `225`.
/// - `220 ~ 830 nm` butted: `count = 1`, `offset = 305.0`, `widest = 220`,
///   nearest = farthest gap = `260`.
#[test]
fn contact_places_expands_same_net_diffusion_for_case_a_steps() {
    let cases = [
        // (label, ch_x0, step_len, wide_h, wide_reach, cut_x0, cut_y0, exp_offset, exp_gap)
        ("220~700 ordinary", 470, 595, 700, 485, 975, 240, 240.0, 225),
        ("220~830 butted", 580, 630, 830, 520, 1120, 305, 305.0, 260),
    ];
    for (label, ch_x0, step_len, wide_h, wide_reach, cut_x0, cut_y0, exp_offset, exp_gap) in cases {
        let ch = rect(ch_x0, 0, ch_x0 + 280, 220);
        let x1 = ch.x1;
        let far = x1 + step_len;
        let outer_cut = rect(70, 70, 290, 290);
        let shared_cut = rect(cut_x0, cut_y0, cut_x0 + 220, cut_y0 + 220);
        let f = finger("M1", ch, rect(0, 0, far, wide_h), Some(Side::Left));
        let measured = Measured::new(
            vec![f.clone()],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![
                // Outer flared end on net 1 ("s"): base + pad.
                (rect(0, 0, ch_x0, 220), 1),
                (rect(0, 0, 360, 360), 1),
                // Shared Case A `[narrow, wide]` on net 2 ("x").
                (rect(x1, 0, far, 220), 2),
                (rect(far - wide_reach, 0, far, wide_h), 2),
                // Unrelated diffusion on net 3 ("d") past the wide channel.
                (rect(far + 280, 0, far + 720, wide_h), 3),
            ],
            vec![
                outer_cut,
                shared_cut,
                rect(far + 390, cut_y0, far + 610, cut_y0 + 220),
            ],
            vec![String::new(), "s".into(), "x".into(), "d".into()],
        );
        let places = contact_places(&f, &measured);
        assert_eq!(places.len(), 2, "{label}: source + drain");
        // Right side (Drain) is the shared Case A step on "x".
        assert_eq!(places[1].0, Role::Drain, "{label}");
        assert_eq!(
            places[1].1,
            [
                Num::Int(1),
                Num::Float(exp_offset),
                Num::Int(220),
                Num::Int(exp_gap),
                Num::Int(exp_gap),
            ],
            "{label}"
        );
    }
}

/// Straight `420 ~ 1500 nm` preservation regression: when `narrow` (`420 nm`)
/// directly overlaps a bottom contact (`on` is non-empty), `contact_places`
/// stops without expanding into upper contacts on `wide`, preserving straight
/// stepped contact metrics; uncontacted bare diffusion stays at `count = 0`.
#[test]
fn contact_places_preserves_straight_420_1500_step_and_bare_diffusion() {
    let ch_420 = rect(440, 0, 720, 420);
    // `narrow` covers y = 0..420 and directly overlaps `bot_cut` (y = 100..320);
    // `wide` holds two additional upper contacts at y = 570..790 and 1040..1260.
    let bot_cut = rect(830, 100, 1050, 320);
    let mid_cut = rect(830, 570, 1050, 790);
    let top_cut = rect(830, 1040, 1050, 1260);
    let f = finger("M1", ch_420, rect(0, 0, 1595, 1500), Some(Side::Left));
    let measured = Measured::new(
        vec![f.clone()],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![
            // Left: bare uncontacted diffusion on net 1 ("bare"), plus a
            // disconnected same-net diffusion elsewhere with a cut (must not
            // pull in disconnected cuts).
            (rect(160, 0, 440, 420), 1),
            (rect(-1000, 0, -500, 420), 1),
            // Right: straight `420 ~ 1500` step on net 2 ("x").
            (rect(720, 0, 1315, 420), 2),
            (rect(830, 0, 1315, 1500), 2),
        ],
        vec![rect(-860, 100, -640, 320), bot_cut, mid_cut, top_cut],
        vec![String::new(), "bare".into(), "x".into()],
    );
    let places = contact_places(&f, &measured);
    assert_eq!(places.len(), 2);
    // Left (Source): bare uncontacted diffusion stays at count = 0.
    assert_eq!(
        places[0],
        (
            Role::Source,
            [
                Num::Int(0),
                Num::Int(0),
                Num::Int(420),
                Num::Int(280),
                Num::Int(280),
            ]
        )
    );
    // Right (Drain): direct overlap on `bot_cut` stops expansion (count = 1,
    // not 3; offset = 0.0; widest uncovered = 100; gap = 110).
    assert_eq!(
        places[1],
        (
            Role::Drain,
            [
                Num::Int(1),
                Num::Float(0.0),
                Num::Int(100),
                Num::Int(110),
                Num::Int(110),
            ]
        )
    );
}
