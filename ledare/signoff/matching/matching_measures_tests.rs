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

fn gf180_tech() -> tech::Tech {
    use buffa::Message;

    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("GF180MCUD rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("descriptor bytes");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("descriptor decodes");
    tech::Tech::new(pdk).expect("gf180mcuD tech")
}

/// Converts a `devices::mos::Row` emitted by `mos_row` into a `Measured`
/// snapshot plus the `Finger` for the narrow channel of width `narrow_w`.
fn measured_from_row(row: &devices::mos::Row, narrow_w: i64) -> (Finger, Measured) {
    let ch = row
        .shapes
        .iter()
        .find(|s| s.layer == "diff" && s.net.is_empty() && s.rect.height() == narrow_w)
        .expect("narrow channel")
        .rect;
    let f = finger("M1", ch, row.active, Some(Side::Left));
    let mut names = vec![String::new()];
    let mut net_id = |name: &str| -> u32 {
        if name.is_empty() {
            return 0;
        }
        if let Some(pos) = names.iter().position(|n| n == name) {
            return pos as u32;
        }
        names.push(name.to_string());
        (names.len() - 1) as u32
    };
    let mut diffusion = Vec::new();
    let mut contacts = Vec::new();
    for s in &row.shapes {
        if s.layer == "diff" && !s.net.is_empty() {
            let id = net_id(&s.net);
            diffusion.push((s.rect, id));
        } else if s.layer == "contact" {
            contacts.push(s.rect);
        }
    }
    let measured = Measured::new(
        vec![f.clone()],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        diffusion,
        contacts,
        names,
    );
    (f, measured)
}

fn gf_step_row(narrow_w: i64, wide_w: i64, butted: bool) -> devices::mos::Row {
    let tech = gf180_tech();
    let (s_l, d_r) = if butted { ("vss", "vss") } else { ("s", "d") };
    let mk = |device: &str, s: &str, d: &str, width: i64, matched: bool| devices::mos::Group {
        device: device.into(),
        d: d.into(),
        g: "g".into(),
        s: s.into(),
        b: "vss".into(),
        cell: "nfet_03v3".into(),
        device_class: "core".into(),
        polarity: devices::mos::NMOS,
        width,
        length: 280,
        fingers: 1,
        flipped: false,
        dummy: false,
        matched,
    };
    let groups = [
        mk("ML", s_l, "x", narrow_w, true),
        mk("MR", "x", d_r, wide_w, false),
    ];
    devices::mos::mos_row(
        &tech,
        tech::LeastRows::default(),
        &groups,
        &devices::mos::RowOptions {
            marks: vec![devices::mos::SHARE.into()],
            butted,
            widths: vec![narrow_w, wide_w],
            ..devices::mos::RowOptions::default()
        },
    )
    .expect("mos_row")
}

/// Emitted `mos_row` Case A default-spacing fixtures (`220 ~ 700 nm` ordinary
/// and `220 ~ 830 nm` butted, 1 `280 nm`-long finger per group, shared gate
/// net `"g"`, matched `220 nm` device with unmatched wide neighbor): when
/// channel-adjacent `narrow` diffusion overlaps zero contacts, `contact_places`
/// expands to connected same-net diffusion and reports exact contact metrics:
/// - `220 ~ 700 nm` ordinary: `count = 1`, `offset = 240.0`, `widest = 220`,
///   nearest = farthest gap = `225`.
/// - `220 ~ 830 nm` butted: `count = 1`, `offset = 305.0`, `widest = 220`,
///   nearest = farthest gap = `260`.
#[test]
fn contact_places_expands_same_net_diffusion_for_case_a_steps() {
    let cases = [
        ("220~700 ordinary", 700, false, 240.0, 225),
        ("220~830 butted", 830, true, 305.0, 260),
    ];
    for (label, wide_w, butted, exp_offset, exp_gap) in cases {
        let row = gf_step_row(220, wide_w, butted);
        let (f, measured) = measured_from_row(&row, 220);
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

/// Emitted `mos_row` straight `420 ~ 1500 nm` preservation regression: when
/// `narrow` (`420 nm`) directly overlaps the bottom contact (`on` is
/// non-empty), `contact_places` stops without expanding into the upper two
/// contacts on `wide`, preserving straight stepped contact metrics; uncontacted
/// bare diffusion stays at `count = 0`.
#[test]
fn contact_places_preserves_straight_420_1500_step_and_bare_diffusion() {
    // 1. Emitted `420 ~ 1500 nm` straight step: `narrow` directly overlaps the
    // bottom cut at y = 170..390 (not the upper two cuts at 640..860 and
    // 1110..1330), so `count == 1`, `offset == 70.0`, `widest == 170`,
    // `nearest == farthest == 225`.
    let row = gf_step_row(420, 1500, false);
    let (f_step, measured_step) = measured_from_row(&row, 420);
    let places_step = contact_places(&f_step, &measured_step);
    assert_eq!(places_step.len(), 2);
    assert_eq!(
        places_step[1],
        (
            Role::Drain,
            [
                Num::Int(1),
                Num::Float(70.0),
                Num::Int(170),
                Num::Int(225),
                Num::Int(225),
            ]
        )
    );

    // 2. Uncontacted bare diffusion beside a disconnected same-net contacted
    // diffusion stays at `count = 0` without pulling in disconnected cuts.
    let ch_420 = rect(440, 0, 720, 420);
    let f = finger("M1", ch_420, rect(160, 0, 720, 420), Some(Side::Left));
    let measured = Measured::new(
        vec![f.clone()],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![(rect(160, 0, 440, 420), 1), (rect(-1000, 0, -500, 420), 1)],
        vec![rect(-860, 100, -640, 320)],
        vec![String::new(), "bare".into()],
    );
    let places = contact_places(&f, &measured);
    assert_eq!(places.len(), 1);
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
}

/// A seeded xorshift sequence, of the cells that the scans and the trees
/// are held alike on.
struct Seeded(u64);

impl Seeded {
    fn below(&mut self, n: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as i64
    }

    fn one_in(&mut self, n: i64) -> bool {
        self.below(n) == 0
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as i64) as usize]
    }

    /// A rectangle within the cell's rows and arrays, a tenth of them with
    /// their x edges out of order.
    fn rect(&mut self) -> Rect {
        let (x0, y0) = (self.below(40_000) - 3_000, self.below(70_000) - 3_000);
        let (x1, y1) = (x0 + 1 + self.below(8_000), y0 + 1 + self.below(8_000));
        if self.one_in(10) {
            rect(x1, y0, x0, y1)
        } else {
            rect(x0, y0, x1, y1)
        }
    }
}

/// The names of the seeded cells' nets and drawings.
const SEEDED_NAMES: [&str; 11] = ["", "s", "d", "n1", "g", "top", "b0", "b1", "x", "X1", "X2"];

fn seeded_id(name: &str) -> u32 {
    SEEDED_NAMES
        .iter()
        .position(|n| *n == name)
        .expect("a name") as u32
}

/// `r` as drawn, gates along y, or turned to put them along x.
fn turned(r: Rect, along_y: bool) -> Rect {
    if along_y {
        r
    } else {
        rect(r.y0, r.x0, r.y1, r.x1)
    }
}

/// Three rows of fingers, the third turned, with the diffusion beside each
/// gate, at times split in two along it, at times bare, and contacts on it,
/// on both halves of a split side, or only on diffusion of the side's net
/// beyond it; arrays of strips and of plates, a few with their edges out of
/// order, abutting or apart, alike or not; and conductors over and under
/// them, some on the edge of a gate or a unit, some repeated, some out of
/// order.
fn seeded_cell(seed: u64) -> Measured {
    let mut rng = Seeded(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
    let (mut fingers, mut diffusion, mut contacts) = (Vec::new(), Vec::new(), Vec::new());
    let mut edges: Vec<Rect> = Vec::new();
    for row in 0..3 {
        let along_y = row != 2;
        let y0 = row * 4000 + rng.below(50);
        let count = 6 + rng.below(10);
        let run = turned(rect(-700, y0, count * 900 + 700, y0 + 1000), along_y);
        for k in 0..count {
            let x = k * 900 + rng.below(40);
            let width = 150 + rng.below(100);
            let channel = turned(rect(x, y0, x + width, y0 + 1000), along_y);
            edges.push(channel);
            let device = rng.pick(&["M0", "M1", "M2", "M3", "M4", "MD"]);
            fingers.push(Finger {
                path: if rng.one_in(5) { "X1" } else { "" }.to_string(),
                device: device.to_string(),
                channel,
                direction: if along_y { Axis::Y } else { Axis::X },
                source: rng.pick(&[None, Some(Side::Left), Some(Side::Right)]),
                diffusion: run,
                well: rng.pick(&[Within::In, Within::Out, Within::Across]),
                region: rng.pick(&[None, Some(0), Some(1)]),
                wells: (0..rng.below(3))
                    .map(|_| {
                        let (x, y) = (rng.below(20_000), rng.below(14_000));
                        Edge {
                            x0: x,
                            y0: y,
                            x1: x + rng.below(3_000),
                            y1: y,
                        }
                    })
                    .collect(),
                dummy: device == "MD",
            });
            for (lo, hi) in [(x - 300, x), (x + width, x + width + 300)] {
                if rng.one_in(6) {
                    continue;
                }
                let net = seeded_id(rng.pick(&["s", "d", "n1", ""]));
                if rng.one_in(4) {
                    diffusion.push((turned(rect(lo, y0, hi, y0 + 500), along_y), net));
                    diffusion.push((turned(rect(lo, y0 + 500, hi, y0 + 1000), along_y), net));
                } else {
                    diffusion.push((turned(rect(lo, y0, hi, y0 + 1000), along_y), net));
                }
                match rng.below(4) {
                    0 => {}
                    1 => contacts.push(turned(rect(lo + 60, y0 + 400, hi - 60, y0 + 600), along_y)),
                    2 => {
                        let (b0, b1) = if lo < x {
                            (lo - 300, lo)
                        } else {
                            (hi, hi + 300)
                        };
                        diffusion.push((turned(rect(b0, y0, b1, y0 + 1000), along_y), net));
                        contacts.push(turned(rect(b0 + 60, y0 + 300, b1 - 60, y0 + 500), along_y));
                    }
                    _ => {
                        contacts.push(turned(rect(lo + 60, y0 + 100, hi - 60, y0 + 300), along_y));
                        contacts.push(turned(rect(lo + 60, y0 + 700, hi - 60, y0 + 900), along_y));
                    }
                }
                if rng.one_in(8) {
                    let again = *contacts.last().unwrap_or(&rect(lo, y0, hi, y0 + 1000));
                    contacts.push(rect(again.x1, again.y0, again.x0, again.y1));
                }
            }
        }
    }
    let mut units = Vec::new();
    let over: Vec<String> = (["m4", "m5", "capm"].iter())
        .filter(|_| !rng.one_in(3))
        .map(|l| l.to_string())
        .collect();
    for (kind, devices, base) in [
        (Kind::Resistor, ["R0", "R1", "R2", "RD", "RX"], 20_000),
        (Kind::Capacitor, ["C0", "C1", "C2", "CD", "CX"], 45_000),
    ] {
        let (cols, rows) = (3 + rng.below(6), 2 + rng.below(4));
        let (gap_x, gap_y) = (rng.pick(&[0, 500, 1500]), rng.pick(&[0, 700]));
        for c in 0..cols {
            for r in 0..rows {
                let width = if rng.one_in(5) { 900 } else { 1000 };
                let x = c * (1000 + gap_x) + if rng.one_in(6) { rng.below(300) } else { 0 };
                let y = base + r * (2000 + gap_y);
                let device = rng.pick(&devices);
                let mut body = rect(x, y, x + width, y + 2000);
                if device.ends_with('X') && rng.one_in(3) {
                    body = rect(body.x1, body.y0, body.x0, body.y1);
                }
                edges.push(body);
                units.push(Unit {
                    path: String::new(),
                    device: device.to_string(),
                    kind,
                    body,
                    direction: match kind {
                        Kind::Resistor => Some(if rng.one_in(3) { Axis::X } else { Axis::Y }),
                        Kind::Capacitor => None,
                    },
                    a_side: None,
                    contacts: vec![2, 2],
                    well: rng.pick(&[Within::In, Within::Out]),
                    region: rng.pick(&[None, Some(0)]),
                    over: (kind == Kind::Capacitor).then(|| over.clone()),
                    dummy: device.ends_with('D'),
                });
            }
        }
    }
    let nets = ["s", "d", "n1", "g", "top", "b0", "b1", "x", ""];
    let conductors = |layers: &[&str], rng: &mut Seeded| -> Vec<(String, Vec<Shape>)> {
        let mut found = Vec::new();
        let start = rng.below(layers.len() as i64) as usize;
        for at in 0..layers.len() {
            let layer = layers[(start + at) % layers.len()];
            if rng.one_in(4) {
                continue;
            }
            let mut shapes: Vec<Shape> = Vec::new();
            for _ in 0..(5 + rng.below(60)) {
                let r = if rng.one_in(4) {
                    // On the edge of a gate or a unit, touching it alone.
                    let e = edges[rng.below(edges.len() as i64) as usize];
                    rect(e.x0.max(e.x1), e.y0, e.x0.max(e.x1) + 400, e.y1)
                } else {
                    rng.rect()
                };
                shapes.push(Shape {
                    rect: r,
                    net: seeded_id(rng.pick(&nets)),
                    scope: seeded_id(rng.pick(&["", "X1", "X2"])),
                });
                if rng.one_in(10) {
                    shapes.push(*shapes.last().expect("a shape"));
                }
            }
            found.push((layer.to_string(), shapes));
        }
        found
    };
    let metal = conductors(&METALS, &mut rng);
    let under = conductors(&UNDER_METALS, &mut rng);
    Measured::new(
        fingers,
        units,
        metal,
        under,
        diffusion,
        contacts,
        SEEDED_NAMES.iter().map(|n| n.to_string()).collect(),
    )
}

/// The rules that read the cell's trees, each measured alone, as a rule
/// that raises stops the rest; and every rule together.
fn seeded_rule_lists() -> Vec<Vec<String>> {
    let every = [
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
        NON_MINIMUM,
        COMMON_CENTROID,
        DISPERSION_RULE,
        COMPACTNESS,
        SAME_WELL_EDGES,
        NO_UNRELATED,
    ];
    let indexed = [SAME_CONTACTS, DUMMIES, SAME_METAL, NO_MIM, NO_UNRELATED];
    std::iter::once(&every[..])
        .chain(indexed.iter().map(std::slice::from_ref))
        .map(|rules| rules.iter().map(|r| r.to_string()).collect())
        .collect()
}

/// Every group's measures of the seeded cell `measured`: of transistors at
/// the top and in X1, and of strips and of plates, by `rule_lists`.
fn seeded_measures(measured: &Measured, seed: u64, rule_lists: &[Vec<String>]) -> Vec<Measures> {
    let mut rng = Seeded(seed.wrapping_add(17));
    let mut pick = |from: &[&'static str]| -> Vec<&'static str> {
        let mut chosen: Vec<&str> = from.iter().copied().filter(|_| !rng.one_in(3)).collect();
        if chosen.len() < 2 {
            chosen = from[..2].to_vec();
        }
        chosen
    };
    let groups = [
        (
            "",
            Devices::Mosfets,
            "nfet",
            pick(&["M0", "M1", "M2", "M3", "M4"]),
        ),
        ("X1", Devices::Mosfets, "nfet", vec!["M0", "M1"]),
        (
            "",
            Devices::Passives(Kind::Resistor),
            "r",
            pick(&["R0", "R1", "R2"]),
        ),
        (
            "",
            Devices::Passives(Kind::Capacitor),
            "c",
            pick(&["C0", "C1", "C2"]),
        ),
    ];
    let sizes = Sizes {
        multiple: 2.0,
        least: HashMap::from([(("nfet".to_string(), 1), (100, 100))]),
        passive: HashMap::from([
            ((Kind::Resistor, "r".to_string()), (400, 1000)),
            ((Kind::Capacitor, "c".to_string()), (500, 500)),
        ]),
    };
    let related: HashSet<String> = ["MD", "RD"].iter().map(|n| n.to_string()).collect();
    let mut found = Vec::new();
    for (path, devices, class, names) in groups {
        let members: Vec<Member> = (names.iter().enumerate())
            .map(|(i, name)| Member {
                name: name.to_string(),
                own: (["s", "d", "n1", "g", "top", "b0", "b1"].iter())
                    .cycle()
                    .skip(seed as usize + i)
                    .take(2 + i)
                    .map(|n| n.to_string())
                    .collect(),
                class: class.to_string(),
                polarity: 1,
            })
            .collect();
        for rules in rule_lists {
            found.push(measure(
                measured,
                path,
                devices,
                &members,
                rules,
                &related,
                Some(&sizes),
            ));
        }
    }
    found
}

/// The rules measure each seeded cell to the bit alike whether they scan
/// its lists or read their trees, from the first query or from the one
/// that pays for each, the cells' rectangles on each other's edges, out of
/// order, repeated and touching only at corners among them; and the cells
/// pass and fail each rule that reads a tree.
#[test]
fn the_trees_find_what_the_scans_find() {
    let rule_lists = seeded_rule_lists();
    let mut verdicts: HashSet<(&str, bool)> = HashSet::new();
    let (mut built, mut scanned) = (false, false);
    for seed in 0..30 {
        let cell = seeded_cell(seed);
        let linear = seeded_measures(&cell.clone().with_scan(Scan::Linear), seed, &rule_lists);
        let words = format!("{linear:?}");
        let indexed = seeded_measures(&cell.clone().with_scan(Scan::Indexed), seed, &rule_lists);
        assert_eq!(format!("{indexed:?}"), words, "seed {seed}, every tree");
        let amortized = cell.clone();
        let found = seeded_measures(&amortized, seed, &rule_lists);
        assert_eq!(format!("{found:?}"), words, "seed {seed}, trees that pay");
        let trees = (amortized.metal_trees.iter())
            .chain(&amortized.under_trees)
            .chain([&amortized.diffusion_tree, &amortized.contacts_tree])
            .chain(&amortized.bodies_trees);
        for tree in trees {
            built |= tree.get().is_some();
            scanned |= tree.get().is_none();
        }
        for measures in &linear {
            for outcome in &measures.outcomes {
                if let Outcome::Measured(rule, _) = outcome
                    && rule.inapplicable.is_empty()
                {
                    verdicts.insert((rule.rule, rule.passed));
                }
            }
        }
    }
    assert!(
        built && scanned,
        "some lists' trees paid for themselves, and some didn't"
    );
    for rule in [SAME_CONTACTS, DUMMIES, SAME_METAL, NO_MIM, NO_UNRELATED] {
        assert!(verdicts.contains(&(rule, true)), "{rule} passed");
        assert!(verdicts.contains(&(rule, false)), "{rule} failed");
    }
}

/// A contact on both halves of a source split along its gate is one
/// contact of it, however many of the source's rectangles a tree finds it
/// over.
#[test]
fn a_contact_on_two_runs_of_a_side_counts_once() {
    let fingers = vec![
        finger(
            "M1",
            rect(0, 0, 200, 1000),
            rect(-300, 0, 500, 1000),
            Some(Side::Left),
        ),
        finger(
            "M2",
            rect(2000, 0, 2200, 1000),
            rect(1700, 0, 2500, 1000),
            Some(Side::Left),
        ),
    ];
    let diffusion = vec![
        (rect(-300, 0, 0, 500), 1),
        (rect(-300, 500, 0, 1000), 1),
        (rect(200, 0, 500, 1000), 2),
        (rect(1700, 0, 2000, 1000), 1),
        (rect(2200, 0, 2500, 1000), 2),
    ];
    let contacts = vec![
        rect(-240, 400, -60, 600),
        rect(260, 400, 440, 600),
        rect(1760, 400, 1940, 600),
        rect(2260, 400, 2440, 600),
    ];
    let names = vec![String::new(), "s".to_string(), "d".to_string()];
    let cell = Measured::new(fingers, vec![], vec![], vec![], diffusion, contacts, names);
    for scan in [Scan::Linear, Scan::Indexed] {
        let measured = cell.clone().with_scan(scan);
        let rule = only(&measured_rules(&measured, &["M1", "M2"], &[SAME_CONTACTS])).clone();
        assert_eq!((rule.value, rule.passed), (0.0, true), "{scan:?}");
    }
}

/// The same contact positions gives, beside its value, how far apart the
/// members' numbers of contacts are, `count`, which fails it whatever the
/// spread: so a parent that adds a contact beside a member adds to the
/// shortfall, which comparing the value alone wouldn't see.
#[test]
fn the_same_contact_positions_count_the_contacts_apart() {
    let fingers = vec![
        finger(
            "M1",
            rect(0, 0, 200, 1000),
            rect(-300, 0, 500, 1000),
            Some(Side::Left),
        ),
        finger(
            "M2",
            rect(2000, 0, 2200, 1000),
            rect(1700, 0, 2500, 1000),
            Some(Side::Left),
        ),
    ];
    let diffusion = vec![
        (rect(-300, 0, 0, 1000), 1),
        (rect(200, 0, 500, 1000), 2),
        (rect(1700, 0, 2000, 1000), 1),
        (rect(2200, 0, 2500, 1000), 2),
    ];
    let contact = |x: i64, y: i64| rect(x, y, x + 180, y + 200);
    let names = vec![String::new(), "s".to_string(), "d".to_string()];
    let parts = |contacts: Vec<Rect>| {
        let cell = Measured::new(
            fingers.clone(),
            vec![],
            vec![],
            vec![],
            diffusion.clone(),
            contacts,
            names.clone(),
        );
        let found = measured_rules(&cell, &["M1", "M2"], &[SAME_CONTACTS]);
        match &found.outcomes[..] {
            [Outcome::Measured(rule, Some(parts))] => (rule.clone(), parts.clone()),
            other => panic!("the rule and its parts, not {other:?}"),
        }
    };
    let alike = vec![
        contact(-240, 400),
        contact(260, 400),
        contact(1760, 400),
        contact(2260, 400),
    ];
    let (rule, found) = parts(alike.clone());
    assert!(rule.passed);
    assert_eq!(
        found,
        [
            ("value".to_string(), Part::Float(rule.value)),
            ("count".to_string(), Part::Int(0)),
        ]
    );
    // A second contact on M1's source, beside the first, along its gate.
    let mut more = alike;
    more.push(contact(-240, 700));
    let (rule, found) = parts(more);
    assert!(!rule.passed);
    assert_eq!(
        found,
        [
            ("value".to_string(), Part::Float(rule.value)),
            ("count".to_string(), Part::Int(1)),
        ]
    );
}

/// Of two units as near beside a unit, the first in the cell's order is
/// the one beside it, whichever of them a tree meets first: an identical
/// one after an unlike one leaves the unit without a dummy there, and
/// before it gives it one.
#[test]
fn a_unit_s_neighbour_is_the_first_of_the_nearest() {
    let strip = |device: &str, body: Rect| Unit {
        path: String::new(),
        device: device.to_string(),
        kind: Kind::Resistor,
        body,
        direction: Some(Axis::Y),
        a_side: None,
        contacts: vec![2, 2],
        well: Within::Out,
        region: None,
        over: None,
        dummy: false,
    };
    let unlike = strip("RX", rect(1500, 0, 2400, 4000));
    let identical = strip("RX", rect(1500, 0, 2500, 4000));
    for (first, second, short) in [(&unlike, &identical, 2.0), (&identical, &unlike, 1.0)] {
        let units = vec![
            strip("R0", rect(0, 0, 1000, 4000)),
            strip("RX", rect(-1500, 0, -500, 4000)),
            first.clone(),
            second.clone(),
            strip("R1", rect(3000, 0, 4000, 4000)),
        ];
        let cell = Measured::new(vec![], units, vec![], vec![], vec![], vec![], vec![]);
        for scan in [Scan::Linear, Scan::Indexed] {
            let members = [member("R0"), member("R1")];
            let found = measure(
                &cell.clone().with_scan(scan),
                "",
                Devices::Passives(Kind::Resistor),
                &members,
                &[DUMMIES.to_string()],
                &HashSet::new(),
                None,
            );
            assert_eq!(only(&found).value, short, "{scan:?}");
        }
    }
}

/// For three or more members whose centroids differ, `common_centroid` and
/// `interdigitation` name each member's signed offset along the rule's
/// worst axis from the group's area-weighted centroid, while pairs and
/// coinciding groups keep their short text.
#[test]
fn centroid_details_name_each_member_s_offset_for_three_or_more() {
    let square = |device: &str, cx: i64, cy: i64| {
        let ch = rect(cx - 500, cy - 500, cx + 500, cy + 500);
        finger(device, ch, ch, None)
    };
    let check = |fingers: Vec<Finger>, names: &[&str], rule: &str| {
        let cell = Measured::new(fingers, vec![], vec![], vec![], vec![], vec![], vec![]);
        only(&measured_rules(&cell, names, &[rule])).clone()
    };

    // Unequal member areas along x: C6 (4 units) sits on the group's
    // centroid while C7_0 (1) and C7_2 (3) stand -18 and +6 um from it.
    let weighted_x = vec![
        square("C6", 5_000, 0),
        square("C6", 17_000, 0),
        square("C6", 29_000, 0),
        square("C6", 41_000, 0),
        square("C7_0", 5_000, 0),
        square("C7_2", 17_000, 0),
        square("C7_2", 29_000, 0),
        square("C7_2", 41_000, 0),
    ];
    let names = &["C6", "C7_0", "C7_2"];
    assert_eq!(
        check(weighted_x.clone(), names, COMMON_CENTROID).detail,
        "centroids 24 um apart along x: C6 0, C7_0 -18 and C7_2 +6 um from the group's centroid"
    );
    assert_eq!(
        check(weighted_x, names, INTERDIGITATION_RULE).detail,
        "centroids 24 um apart along x, 0.67 of the group's extent there (36 um): \
         C6 0, C7_0 -18 and C7_2 +6 um from the group's centroid"
    );

    // Along y.
    let along_y = vec![
        square("M1", 0, 0),
        square("M2", 0, 5_000),
        square("M3", 0, 10_000),
    ];
    assert_eq!(
        check(along_y.clone(), &["M1", "M2", "M3"], COMMON_CENTROID).detail,
        "centroids 10 um apart along y: M1 -5, M2 0 and M3 +5 um from the group's centroid"
    );
    assert_eq!(
        check(along_y, &["M1", "M2", "M3"], INTERDIGITATION_RULE).detail,
        "centroids 10 um apart along y, 1.00 of the group's extent there (10 um): \
         M1 -5, M2 0 and M3 +5 um from the group's centroid"
    );

    // Binary-weighted outlier against tied symmetric members.
    let cdac = vec![
        square("C2", -100_000, 0),
        square("C3", -10_000, 0),
        square("C3", 10_000, 0),
        square("C4", -20_000, 0),
        square("C4", -10_000, 0),
        square("C4", 10_000, 0),
        square("C4", 20_000, 0),
        square("C5", -20_000, -2_000),
        square("C5", -10_000, -2_000),
        square("C5", 10_000, -2_000),
        square("C5", 20_000, -2_000),
        square("C5", -20_000, 2_000),
        square("C5", -10_000, 2_000),
        square("C5", 10_000, 2_000),
        square("C5", 20_000, 2_000),
    ];
    assert_eq!(
        check(cdac, &["C2", "C3", "C4", "C5"], COMMON_CENTROID).detail,
        "centroids 100 um apart along x: C2 -93.3, C3 +6.67, C4 +6.67 and C5 +6.67 um \
         from the group's centroid"
    );

    // Each rule names offsets along its own worst axis: common_centroid
    // picks x (20 um > 10 um), while interdigitation picks y (1.00 > 0.20).
    let split_axes = vec![
        square("M1", 0, 0),
        square("M1", 100_000, 0),
        square("M2", 50_000, 5_000),
        square("M3", 70_000, 10_000),
    ];
    assert_eq!(
        check(split_axes.clone(), &["M1", "M2", "M3"], COMMON_CENTROID).detail,
        "centroids 20 um apart along x: M1 -5, M2 -5 and M3 +15 um from the group's centroid"
    );
    assert_eq!(
        check(split_axes, &["M1", "M2", "M3"], INTERDIGITATION_RULE).detail,
        "centroids 10 um apart along y, 1.00 of the group's extent there (10 um): \
         M1 -3.75, M2 +1.25 and M3 +6.25 um from the group's centroid"
    );

    // Two members stay concise even with unequal areas.
    let ratioed_pair = vec![
        square("M1", 0, 0),
        square("M2", 10_000, 0),
        square("M2", 10_000, 2_000),
        square("M2", 10_000, 4_000),
    ];
    assert_eq!(
        check(ratioed_pair.clone(), &["M1", "M2"], COMMON_CENTROID).detail,
        "centroids 10 um apart along x"
    );
    assert_eq!(
        check(ratioed_pair, &["M1", "M2"], INTERDIGITATION_RULE).detail,
        "centroids 10 um apart along x, 1.00 of the group's extent there (10 um)"
    );

    // Coinciding centroids stay short, and exact integer arithmetic keeps
    // centered members at 0 even when translated far from the origin.
    for shift in [0_i64, 100_000_000] {
        let coinciding = vec![
            square("M1", shift, 0),
            square("M1", shift + 3_000, 0),
            square("M1", shift + 6_000, 0),
            square("M2", shift + 3_000, 0),
            square("M3", shift + 1_000, 0),
            square("M3", shift + 5_000, 0),
        ];
        assert_eq!(
            check(coinciding.clone(), &["M1", "M2", "M3"], COMMON_CENTROID).detail,
            "centroids 0 um apart along x",
            "shift={shift}"
        );
        assert_eq!(
            check(coinciding, &["M1", "M2", "M3"], INTERDIGITATION_RULE).detail,
            "centroids within 10 nm of each other",
            "shift={shift}"
        );

        let shifted = vec![
            square("M1", shift, 0),
            square("M2", shift + 3_000, 0),
            square("M2", shift + 6_000, 0),
            square("M2", shift + 9_000, 0),
            square("M3", shift + 12_000, 0),
        ];
        assert_eq!(
            check(shifted, &["M1", "M2", "M3"], COMMON_CENTROID).detail,
            "centroids 12 um apart along x: M1 -6, M2 0 and M3 +6 um from the group's centroid",
            "shift={shift}"
        );
    }

    // Unequal rectangle areas (not just unit counts): three single-finger
    // members where M1's channel has 3x the area of M2's and M3's. The
    // area-weighted group centroid sits at (3*0 + 1*5 + 1*15) / 5 = 4 um,
    // not at the unweighted unit mean 6.67 um.
    let unequal_rects = vec![
        finger(
            "M1",
            rect(-500, -1_500, 500, 1_500),
            rect(-500, -1_500, 500, 1_500),
            None,
        ),
        square("M2", 5_000, 0),
        square("M3", 15_000, 0),
    ];
    assert_eq!(
        check(unequal_rects, &["M1", "M2", "M3"], COMMON_CENTROID).detail,
        "centroids 15 um apart along x: M1 -4, M2 +1 and M3 +11 um from the group's centroid"
    );

    // Passing common_centroid (<= 10 nm) keeps its short text, matching
    // interdigitation's 10 nm threshold.
    let small_spread = vec![square("M1", 0, 0), square("M2", 3, 0), square("M3", 6, 0)];
    let passed = check(small_spread.clone(), &["M1", "M2", "M3"], COMMON_CENTROID);
    assert!(passed.passed);
    assert_eq!(passed.detail, "centroids 0.006 um apart along x");
    assert_eq!(
        check(small_spread, &["M1", "M2", "M3"], INTERDIGITATION_RULE).detail,
        "centroids within 10 nm of each other"
    );

    // Denominators past `signoff_exact::BITS` (192 bits) fall back to
    // float division cleanly.
    let side = 1_000_000_000_000_000_i64;
    let huge = vec![
        finger("M1", rect(0, 0, side, side), rect(0, 0, side, side), None),
        finger(
            "M2",
            rect(2 * side, 0, 3 * side, side),
            rect(2 * side, 0, 3 * side, side),
            None,
        ),
        finger(
            "M3",
            rect(4 * side, 0, 5 * side, side),
            rect(4 * side, 0, 5 * side, side),
            None,
        ),
    ];
    assert_eq!(
        check(huge, &["M1", "M2", "M3"], COMMON_CENTROID).detail,
        "centroids 4000000000000 um apart along x: M1 -2000000000000, M2 0 and \
         M3 +2000000000000 um from the group's centroid"
    );
}
