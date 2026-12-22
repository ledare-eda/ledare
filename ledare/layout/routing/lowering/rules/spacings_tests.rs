// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The spacings, against values derived beside each test or recorded: what
//! two spacings ask on both PDKs, by nets and metal, a larger one replacing
//! a smaller in its place; the drawn space where a PDK gives it and a
//! allow_min_space statement doesn't cover the nets; and the spacings'
//! refusals and statements.

use graph_rust_proto::ledare::routing::Spacing;
use statements::Relaxed;

#[path = "../testing/graph_testing.rs"]
mod graph_testing;

use graph_testing::{graph, nets, pins_and_drawn, tech};

use super::*;

fn spacing(name: &str, a: &[&str], b: &[&str], times: i64, label: &str) -> Spacing {
    Spacing {
        name: name.into(),
        a: a.iter().map(|n| n.to_string()).collect(),
        b: b.iter().map(|n| n.to_string()).collect(),
        times,
        label: label.into(),
        ..Default::default()
    }
}

fn two() -> Vec<Spacing> {
    vec![
        spacing("s1", &["a"], &["b"], 2, ""),
        spacing("s2", &["a", "c"], &["b"], 3, "wide apart"),
    ]
}

fn allow_min_space() -> Vec<Relaxation> {
    vec![Relaxation {
        kind: Relaxed::AllowMinSpace,
        nets: vec!["a".into(), "c".into()],
        layers: vec!["m2".into()],
        why: "the least".into(),
        at: Vec::new(),
    }]
}

fn footprint(layer: &str, net: &str) -> Footprint {
    let p = placing::Expr::new("p", 0);
    Footprint {
        owner: "o".into(),
        layer: layer.into(),
        net: net.into(),
        x0: p.clone(),
        y0: p.clone(),
        x1: p.clone(),
        y1: p,
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

#[test]
fn two_spacings_ask_the_larger_by_nets_and_metal() {
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        let found = spaces_asked(&tech, &two(), &[]).expect("asked");
        let asked: Vec<(Vec<String>, String, i64, String)> = found
            .asked
            .iter()
            .map(|((nets, layer), l)| (nets.clone(), layer.clone(), l.distance, l.by.clone()))
            .collect();
        let mut expected = Vec::new();
        for pair in [["a", "b"], ["b", "c"]] {
            // s1 asks 2*least for a/b; s2 asks 3*least for a/b
            // and b/c. The maximum wins on every upper metal. m1
            // is deliberately absent: spacing statements start at m2.
            for layer in ["m2", "m3", "m4", "m5"] {
                let distance = 3 * tech.space(layer, None).expect("least space");
                expected.push((
                    pair.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
                    layer.to_string(),
                    distance,
                    "wide apart".to_string(),
                ));
            }
        }
        assert_eq!(asked, expected, "{pdk}");
    }
}

#[test]
fn the_drawn_space_is_the_pdks_where_no_statement_lets_the_least_stand() {
    let sky = spaces_asked(&tech("sky130A"), &two(), &[]).expect("asked");
    assert!(sky.drawn.is_empty());
    let gf = tech("gf180mcuD");
    let plain = spaces_asked(&gf, &two(), &[]).expect("asked");
    let drawn: Vec<(&str, i64)> = plain.drawn.iter().map(|(l, d)| (l.as_str(), *d)).collect();
    assert_eq!(
        drawn,
        [
            ("m1", 255),
            ("m2", 310),
            ("m3", 310),
            ("m4", 310),
            ("m5", 510)
        ]
    );
    let least = spaces_asked(&gf, &two(), &allow_min_space()).expect("asked");
    let wide = Some(Least {
        distance: 840,
        by: "wide apart".into(),
    });
    let relaxed = |d: i64| {
        Some(Least {
            distance: d,
            by: DRAWN.into(),
        })
    };
    // Of each pair, as recorded: what `least` finds without the
    // allow_min_space statement and with it, and what `between` gives without
    // it and with it; `asked` is the distance that `least` finds without it.
    for (layer, a, b, plain_found, least_found, between_plain, between_least) in [
        ("m2", "a", "b", wide.clone(), wide.clone(), 310, 280),
        ("m2", "a", "c", relaxed(310), None, 310, 280),
        ("m3", "b", "c", wide.clone(), wide.clone(), 310, 310),
        ("m2", "a", "a", None, None, 280, 280),
        ("m2", "", "b", None, None, 280, 280),
        ("m1", "a", "b", relaxed(255), relaxed(255), 255, 255),
        ("m2", "c", "a", relaxed(310), None, 310, 280),
    ] {
        let (fa, fb) = (footprint(layer, a), footprint(layer, b));
        assert_eq!(
            super::least(&plain, &fa, &fb),
            plain_found,
            "{layer} {a} {b}"
        );
        assert_eq!(
            super::least(&least, &fa, &fb),
            least_found,
            "{layer} {a} {b}"
        );
        assert_eq!(
            asked(Some(&plain), layer, a, b),
            plain_found.map_or(0, |l| l.distance)
        );
        assert_eq!(plain.between(&gf, layer, a, b), Ok(between_plain));
        assert_eq!(least.between(&gf, layer, a, b), Ok(between_least));
    }
    assert_eq!(asked(None, "m2", "a", "b"), 0);
    // On another layer, none.
    assert_eq!(
        super::least(&plain, &footprint("m2", "a"), &footprint("m3", "b")),
        None
    );
}

#[test]
fn the_spacings_are_refused_where_they_cant_mean_anything() {
    let tech = tech("sky130A");
    let (pins, drawn) = pins_and_drawn();
    let check = |spacings: Vec<Spacing>, frozen: bool| {
        let graph = Graph {
            spacings,
            ..graph()
        };
        check_spacings("blk", frozen, &[], &graph, &nets(), &pins, &drawn, &tech)
            .map(|found| found.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .map_err(|e| e.to_string())
    };
    let s = |name: &str, a: &[&str], b: &[&str], times: i64| spacing(name, a, b, times, "");
    assert_eq!(
        check(vec![s("s1", &["a"], &["b"], 2)], false),
        Ok(vec!["spacing(\"a\", \"b\", times=2)".to_string()])
    );
    let named = "spacings need unique, nonempty names without a $ prefix";
    assert_eq!(
        check(vec![s("", &["a"], &["b"], 2)], false),
        Err(format!("spacing '': {named}"))
    );
    assert_eq!(
        check(vec![s("$s", &["a"], &["b"], 2)], false),
        Err(format!("spacing '$s': {named}"))
    );
    assert_eq!(
        check(
            vec![s("s", &["a"], &["b"], 2), s("s", &["a"], &["b"], 3)],
            false
        ),
        Err(format!("spacing 's': {named}"))
    );
    assert_eq!(
        check(vec![s("s", &["a"], &["b"], 0)], false),
        Err("spacing s: times=0: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)".into())
    );
    assert_eq!(
        check(vec![s("s", &["a", "z", "y"], &["b"], 2)], false),
        Err(
            "spacing s: y and z are no net of the graph, its pins or what is drawn before it"
                .into()
        )
    );
    assert_eq!(
        check(vec![s("s", &["a"], &["z"], 2)], false),
        Err("spacing s: z is no net of the graph, its pins or what is drawn before it".into())
    );
    assert_eq!(
        check(vec![s("s", &["a"], &["d"], 2)], false),
        Err("spacing s: a and d have no shapes on one metal of m2, m3, m4, m5, so it keeps nothing apart".into())
    );
    assert_eq!(
        check(vec![s("s", &["a"], &["b"], 2)], true),
        Err("spacing s: spacing(\"a\", \"b\", times=2): blk is finished".into())
    );
}

/// `name`'s descriptor, as `graph_testing::tech` reads it, its least space
/// on every metal from m2 up `space` where it is given.
fn descriptor(name: &str, space: Option<i64>) -> pdk_rust_proto::ledare::Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("an rlocation path");
    let file = runfiles.rlocation(&path).expect("the descriptor");
    let bytes = std::fs::read(file).expect("read");
    let mut pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("decodes");
    if let Some(space) = space {
        let layout = pdk.layout.get_or_insert_default();
        let upper: Vec<String> = layout.metals.iter().skip(1).cloned().collect();
        for layer in &mut layout.layers {
            if upper.contains(&layer.name) {
                layer.min_space_nm = space;
            }
        }
    }
    pdk
}

/// What a spacing of `times` between nets a and b asks on `tech`, as text:
/// each nets' pair, layer and distance, or its refusal.
fn asked_of(tech: &Tech, times: i64) -> String {
    match spaces_asked(tech, &[spacing("apart", &["a"], &["b"], times, "")], &[]) {
        Ok(found) => found
            .entries()
            .map(|((nets, layer), l)| format!("{}/{layer}={}", nets.join("+"), l.distance))
            .collect::<Vec<_>>()
            .join("; "),
        Err(Error::Layout(refused)) => format!("refused: {refused}"),
        Err(Error::Rules(error)) => format!("rules: {error}"),
    }
}

#[test]
fn a_spacings_distance_past_64_bits_is_refused_at_its_first_metal() {
    // On both PDKs, of a grid of 5 nm: `times × space` at the most that the
    // snap to the grid holds in 64 bits, `(2^63 − 1) // 5 × 5`, each metal
    // from m2 up of a least space of 5 nm, taken; one grid step past it,
    // refused at m2; and a `times` of 2^62 of the PDK's own spaces.
    for (pdk, at_limit, past, huge) in EXPECTED_TIMES {
        let limited = Tech::new(descriptor(pdk, Some(5))).expect("rules");
        assert_eq!(limited.grid(), 5);
        let most = (i64::MAX / 5) * 5;
        assert_eq!(asked_of(&limited, most / 5), *at_limit, "{pdk}");
        assert_eq!(asked_of(&limited, most / 5 + 1), *past, "{pdk}");
        let own = Tech::new(descriptor(pdk, None)).expect("rules");
        assert_eq!(asked_of(&own, 1 << 62), *huge, "{pdk}");
    }
}

#[test]
fn a_drawn_space_past_64_bits_is_refused() {
    // gf180mcuD's m2 least spacing at the most whose drawn space, relaxed
    // by its 10%, the rules compute in 64 bits, its hundredths and the 99
    // that rounds them up just within them, computed; a nm past it refused;
    // and on sky130A, which gives no relaxed space, no drawn space at all.
    let held = (i64::MAX - 99) / 10;
    let asked = |pdk: &str, space: i64| {
        let mut descriptor = descriptor(pdk, None);
        let layout = descriptor.layout.get_or_insert_default();
        for layer in layout.layers.iter_mut().filter(|l| l.name == "m2") {
            layer.min_space_nm = space;
        }
        spaces_asked(&Tech::new(descriptor).expect("rules"), &[], &[])
    };
    let found = asked("gf180mcuD", held).expect("asked");
    assert_eq!(found.drawn.get("m2"), Some(&1_014_570_924_054_025_330));
    assert_eq!(
        asked("gf180mcuD", held + 1).map(|_| ()),
        Err(Error::Layout(
            "m2's least spacing, 9.22337e+14 um, relaxed by 10% to Ledare's drawn space, is past \
             the 64 bits of a layout's lengths"
                .into()
        ))
    );
    assert!(asked("sky130A", held + 1).expect("asked").drawn.is_empty());
}

/// The answers, as recorded, by PDK: at the limit, one grid step past it,
/// and of 2^62 times its own spaces.
const EXPECTED_TIMES: &[(&str, &str, &str, &str)] = &[
    (
        "sky130A",
        "a+b/m2=9223372036854775805; a+b/m3=9223372036854775805; a+b/m4=9223372036854775805; a+b/m5=9223372036854775805",
        "refused: spacing apart: times=1844674407370955162 times m2's least spacing, 0.005 um, is past the 64 bits of a layout's lengths",
        "refused: spacing apart: times=4611686018427387904 times m2's least spacing, 0.14 um, is past the 64 bits of a layout's lengths",
    ),
    (
        "gf180mcuD",
        "a+b/m2=9223372036854775805; a+b/m3=9223372036854775805; a+b/m4=9223372036854775805; a+b/m5=9223372036854775805",
        "refused: spacing apart: times=1844674407370955162 times m2's least spacing, 0.005 um, is past the 64 bits of a layout's lengths",
        "refused: spacing apart: times=4611686018427387904 times m2's least spacing, 0.28 um, is past the 64 bits of a layout's lengths",
    ),
];

#[test]
fn spacing_reasons_use_the_label_else_the_whole_literal_name() {
    let tech = tech("sky130A");
    for (name, label, reason) in [
        ("apart", "wide apart", "wide apart"),
        ("apart", "", "spacing apart"),
        (
            "spacing(a, b, times=2)",
            "",
            "spacing spacing(a, b, times=2)",
        ),
    ] {
        let found =
            spaces_asked(&tech, &[spacing(name, &["a"], &["b"], 2, label)], &[]).expect("spacing");
        // Names are opaque identifiers. A picture-looking prefix is not
        // a label; only the explicit label suppresses "spacing ".
        let asked = found
            .asked
            .get(&(vec!["a".into(), "b".into()], "m2".into()))
            .expect("a+b on m2");
        assert_eq!(
            asked.distance,
            2 * tech.space("m2", None).expect("least m2 space")
        );
        assert_eq!(asked.by, reason);
    }
}

#[test]
fn least_distance_and_asked_match_least_across_drawn_asked_and_relaxations() {
    let gf = tech("gf180mcuD");
    let sky = tech("sky130A");
    // Exercise three regimes: (1) completely empty (`sky`, no spacings),
    // (2) drawn-only fast path (`gf`, no spacings, no relaxations), and
    // (3) cached `asked` + `drawn` + `allow_min_space` (both cache miss and hit).
    let cases = [
        ("empty", spaces_asked(&sky, &[], &[]).expect("empty")),
        ("drawn_only", spaces_asked(&gf, &[], &[]).expect("drawn")),
        (
            "asked_and_relaxed",
            spaces_asked(&gf, &two(), &allow_min_space()).expect("mixed"),
        ),
    ];
    let layers = ["m1", "m2", "m3", "via1"];
    let nets = ["", "a", "b", "c", "d"];
    for (label, spaced) in &cases {
        // Query twice per combination to exercise both cache miss and hit.
        for pass in 0..2 {
            for &l1 in &layers {
                for &l2 in &layers {
                    for &na in &nets {
                        for &nb in &nets {
                            let fa = footprint(l1, na);
                            let fb = footprint(l2, nb);
                            let expected = least(spaced, &fa, &fb).map_or(0, |l| l.distance);
                            assert_eq!(
                                least_distance(spaced, &fa, &fb),
                                expected,
                                "{label} pass {pass}: ({l1},{na}) vs ({l2},{nb})"
                            );
                            if l1 == l2 {
                                assert_eq!(
                                    asked(Some(spaced), l1, na, nb),
                                    expected,
                                    "{label} pass {pass}: asked({l1},{na},{nb})"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(asked(None, "m2", "a", "b"), 0);
}
