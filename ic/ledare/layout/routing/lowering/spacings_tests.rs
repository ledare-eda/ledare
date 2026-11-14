//! The spacings as spacings.py gives them, each value the Python's from a
//! scratch run: what two spacings ask on both PDKs, by nets and metal, a
//! larger one replacing a smaller in its place; the drawn space where a
//! PDK gives it and a least_spaces statement doesn't cover the nets; and
//! the spacings' refusals and statements.

use graph_rust_proto::ledare::routing::Spacing;
use statements::Relaxed;

#[path = "graph_testing.rs"]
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

fn least_spaces() -> Vec<Relaxation> {
    vec![Relaxation {
        kind: Relaxed::LeastSpaces,
        nets: vec!["a".into(), "c".into()],
        layers: vec!["m2".into()],
        why: "the least".into(),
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
    for (pdk, m2, m3, m5) in [("sky130A", 420, 900, 4800), ("gf180mcuD", 840, 840, 1380)] {
        let tech = tech(pdk);
        let found = spaces_asked(&tech, &two(), &[]).expect("asked");
        let asked: Vec<(Vec<String>, String, i64, String)> = found
            .asked
            .iter()
            .map(|((nets, layer), l)| (nets.clone(), layer.clone(), l.distance, l.by.clone()))
            .collect();
        let mut expected = Vec::new();
        for pair in [["a", "b"], ["b", "c"]] {
            for (layer, distance) in [("m2", m2), ("m3", m3), ("m4", m3), ("m5", m5)] {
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
    let least = spaces_asked(&gf, &two(), &least_spaces()).expect("asked");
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
    // Each the Python's: what `least` finds, `asked`, and `between`.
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
