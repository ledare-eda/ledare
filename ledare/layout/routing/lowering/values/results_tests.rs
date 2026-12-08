// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arrays' rule's gaps between two cuts and before the routing, a
//! choice's rule held at its one option, a choice's every way, a
//! discovery's passes, each held to an answer recorded on the same values,
//! a pair ruled out found by its two objects, a request's work, its
//! passes' units added in their order, and a report's ways of the vias'
//! cuts by via.

use placing::Expr;

use super::*;

fn footprint(owner: &str, layer: &str) -> Footprint {
    let zero = Expr::new("$zero", 0);
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: String::new(),
        x0: zero.clone(),
        y0: zero.clone(),
        x1: zero.clone(),
        y1: zero,
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

fn names(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|n| n.to_string()).collect()
}

fn held(items: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    items
        .iter()
        .map(|(via, layer)| (via.to_string(), layer.to_string()))
        .collect()
}

fn gaps() -> Ordered<String, (i64, i128)> {
    let mut gaps = Ordered::new();
    gaps.insert("via1".to_string(), (360, 405));
    gaps
}

fn before(crowded: bool) -> Ordered<(String, String), Before> {
    let mut before = Ordered::new();
    before.insert(
        ("v".to_string(), "via1".to_string()),
        Before {
            holders: names(&["row.upper"]),
            crowded,
        },
    );
    before
}

fn pairs() -> BTreeSet<(String, BTreeSet<String>)> {
    BTreeSet::from([("via1".to_string(), names(&["u", "v"]))])
}

#[test]
fn the_gap_between_two_cuts_is_the_space_or_a_step_past_the_reach() {
    let rule = Clusters {
        pairs: pairs(),
        gaps: gaps(),
        tight: held(&[("u", "via1")]),
        before: before(false),
    };
    let none = BTreeSet::new();
    for (a, b, expected) in [
        (("u", "via1"), ("v", "via1"), 405),
        (("v", "via1"), ("u", "via1"), 405),
        (("v", "via1"), ("w", "via1"), 0),
        (("v", "via1"), ("v", "via1"), 0),
        (("v", "via1"), ("u", "via2"), 0),
    ] {
        let found = rule.gap(&footprint(a.0, a.1), &footprint(b.0, b.1), &none);
        assert_eq!(found, expected, "{a:?} {b:?}");
    }
    let untight = Clusters {
        pairs: pairs(),
        gaps: gaps(),
        ..Default::default()
    };
    for (tight, expected) in [
        (vec![], 360),
        (vec![("v", "via1")], 405),
        (vec![("u", "via1")], 405),
        (vec![("w", "via1")], 360),
    ] {
        let found = untight.gap(
            &footprint("v", "via1"),
            &footprint("u", "via1"),
            &held(&tight),
        );
        assert_eq!(found, expected, "{tight:?}");
    }
}

#[test]
fn the_gap_before_the_routing_is_its_holders_and_its_layers() {
    let rule = Clusters {
        pairs: pairs(),
        gaps: gaps(),
        tight: held(&[("u", "via1")]),
        before: before(false),
    };
    let none = BTreeSet::new();
    for (a, b, expected) in [
        (("v", "via1"), ("row.upper", ""), 360),
        (("v", "via1"), ("row.upper", "via1"), 360),
        (("v", "via1"), ("row.upper", "via2"), 0),
        (("v", "via1"), ("other", ""), 0),
        (("u", "via1"), ("row.upper", ""), 0),
    ] {
        let found = rule.before_gap(&footprint(a.0, a.1), &footprint(b.0, b.1), &none);
        assert_eq!(found, expected, "{a:?} {b:?}");
    }
    let (a, b) = (footprint("v", "via1"), footprint("row.upper", ""));
    let crowded = Clusters {
        gaps: gaps(),
        before: before(true),
        ..Default::default()
    };
    assert_eq!(crowded.before_gap(&a, &b, &none), 405);
    let plain = Clusters {
        gaps: gaps(),
        before: before(false),
        ..Default::default()
    };
    assert_eq!(plain.before_gap(&a, &b, &none), 360);
    assert_eq!(plain.before_gap(&a, &b, &held(&[("v", "via1")])), 405);
    let tight = Clusters {
        gaps: gaps(),
        tight: held(&[("v", "via1")]),
        before: before(false),
        ..Default::default()
    };
    assert_eq!(tight.before_gap(&a, &b, &none), 405);
}

fn choice(name: &str, members: &[(&str, &[&str])], options: &[&[(&str, Way)]]) -> CutChoice {
    CutChoice {
        name: name.into(),
        members: members
            .iter()
            .map(|(via, cuts)| (via.to_string(), names(cuts)))
            .collect(),
        options: options
            .iter()
            .map(|o| o.iter().map(|(cut, way)| (cut.to_string(), *way)).collect())
            .collect(),
        axis: None,
        line: None,
        left_out: BTreeSet::new(),
        free: String::new(),
    }
}

#[test]
fn a_choice_of_one_option_holds_its_vias_tight_on_its_two_cuts() {
    let one = choice(
        "u",
        &[("u", &["via1", "via2"]), ("w", &["via2"])],
        &[&[("via1", Way::X), ("via2", Way::One), ("via3", Way::Y)]],
    );
    let two = choice(
        "v",
        &[("v", &["via1"])],
        &[&[("via1", Way::X)], &[("via1", Way::One)]],
    );
    let plain = Clusters {
        gaps: gaps(),
        before: before(false),
        ..Default::default()
    };
    assert_eq!(plain.held(&[one, two]).tight, held(&[("u", "via1")]));
}

#[test]
fn a_choices_every_way_lists_each_way_of_its_first_options_cuts() {
    let two = choice(
        "v",
        &[("v", &["via1"])],
        &[&[("via1", Way::X)], &[("via1", Way::One)]],
    );
    let every = two.every_way();
    let options: Vec<Vec<(String, Way)>> = Way::ALL
        .iter()
        .map(|w| vec![("via1".to_string(), *w)])
        .collect();
    assert_eq!(every.options, options);
    assert_eq!(every.left_out, BTreeSet::from([Way::Y]));
    assert_eq!(way(&two.options[1]), Way::One);
    let one = choice(
        "u",
        &[("u", &["via1"])],
        &[&[("via1", Way::X), ("via2", Way::X), ("via3", Way::X)]],
    );
    let every = one.every_way();
    assert_eq!(every.options.len(), 3);
    assert_eq!(
        every.options[2],
        [("via1", Way::One), ("via2", Way::One), ("via3", Way::One)]
            .map(|(c, w)| (c.to_string(), w))
            .to_vec()
    );
    assert_eq!(every.left_out, BTreeSet::from([Way::Y, Way::One]));
    assert_eq!((every.name, every.members), (one.name, one.members));
}

#[test]
fn a_discovery_keeps_each_pass_that_found_anything() {
    let d = Discovery {
        groups: vec![vec!["u".to_string(), "v".to_string()]],
        passes: vec![Found {
            clusters: Some(Clusters::default()),
            candidates: None,
            pass: Pass::SingleCut,
        }],
    };
    // A pass that found nothing is left out whichever pass it is, though
    // it names one: a `then` that kept every found that differs from an
    // empty one of another pass would keep the draw pass's here.
    let then = d.then(&[
        Found::of(Pass::Decide),
        Found {
            clusters: None,
            candidates: Some(Candidates::default()),
            pass: Pass::Decide,
        },
        Found::of(Pass::Draw),
    ]);
    let kinds: Vec<(bool, bool, Pass)> = then
        .passes
        .iter()
        .map(|f| (f.clusters.is_some(), f.candidates.is_some(), f.pass))
        .collect();
    assert_eq!(
        kinds,
        [(true, false, Pass::SingleCut), (false, true, Pass::Decide)]
    );
    assert_eq!(then.groups, d.groups);
}

#[test]
fn a_pair_ruled_out_is_found_by_its_two_objects_either_way_round() {
    // The proof names a lack's two shapes' objects in its own order, so a
    // pair is found by both of its objects, either way round, and by no
    // other pair that shares one of them.
    let ruled = |items: [&str; 2]| RuledOutPair {
        items: items.iter().map(|i| i.to_string()).collect(),
        relations: Vec::new(),
    };
    let pairs = [ruled(["a", "b"]), ruled(["c", "d"])];
    let found =
        |first: &str, second: &str| ruled_pair(&pairs, first, second).map(|r| r.items.join(" "));
    assert_eq!(found("a", "b").as_deref(), Some("a b"));
    assert_eq!(found("b", "a").as_deref(), Some("a b"));
    assert_eq!(found("d", "c").as_deref(), Some("c d"));
    assert_eq!(found("a", "c"), None);
    assert_eq!(found("a", "a"), None);
}

/// A pass's work of `units` alone, of no call, so that a total shows how
/// its passes' units add up.
fn pass_work(pass: Pass, units: f64) -> PassWork {
    PassWork {
        pass,
        spent: Vec::new(),
        units,
    }
}

#[test]
fn a_requests_work_adds_its_passes_units_in_their_order() {
    // Floating point addition is ordered: 1e16 + 1 + 1 rounds each 1 away
    // (1e16 + 1 is 1e16 in a double, whose step there is 2), where
    // 1 + 1 + 1e16 keeps the 2. `Work::of` adds the passes in the order
    // that they ran, as the metric adds its solves' work, so the two
    // orders give different totals; a sum in another order (sorted, or
    // the last pass first) gives the other's.
    let big_first = Work::of(vec![
        pass_work(Pass::SingleCut, 1e16),
        pass_work(Pass::Decide, 1.0),
        pass_work(Pass::Draw, 1.0),
    ]);
    assert_eq!(big_first.units, 1e16);
    let big_last = Work::of(vec![
        pass_work(Pass::SingleCut, 1.0),
        pass_work(Pass::Decide, 1.0),
        pass_work(Pass::Draw, 1e16),
    ]);
    assert_eq!(big_last.units, 1e16 + 2.0);
    // The passes are kept as given, in their order.
    let order: Vec<Pass> = big_last.passes.iter().map(|p| p.pass).collect();
    assert_eq!(order, [Pass::SingleCut, Pass::Decide, Pass::Draw]);
    // No pass, no work.
    assert_eq!(Work::of(Vec::new()), Work::default());
}

#[test]
fn a_reports_ways_are_each_vias_rooms_by_via_sorted() {
    // u's room of two vias, u and w, along x; v's at one cut; t's along y,
    // of w too, as a report that a message brings may name a via in two
    // rooms: each via its room's way, w the later's (Y, where the first
    // room's would give X), every via of a room (w, where its first via
    // alone would leave it out), sorted by via (t first, where the rooms'
    // order would put u).
    let room = |choice: &str, vias: &[&str], way: Way| RoomTaken {
        choice: choice.into(),
        vias: vias
            .iter()
            .map(|v| RoomVia {
                via: (*v).into(),
                net: "x".into(),
                cuts: names(&["via1"]),
            })
            .collect(),
        way,
        mode: RoomMode::Auto,
        free: choice.into(),
        stated: false,
    };
    let choices = Choices {
        rooms: vec![
            room("u", &["u", "w"], Way::X),
            room("v", &["v"], Way::One),
            room("t", &["t", "w"], Way::Y),
        ],
        ..Choices::default()
    };
    assert_eq!(
        choices.ways().into_iter().collect::<Vec<_>>(),
        [("t", Way::Y), ("u", Way::X), ("v", Way::One), ("w", Way::Y)]
    );
    assert!(Choices::default().ways().is_empty());
}

#[test]
fn clusters_index_matches_clusters_gap_and_before_gap() {
    let empty = Clusters::default();
    let empty_idx = empty.index();
    assert_eq!(
        empty_idx.gap(&footprint("u", "via1"), &footprint("v", "via1"), None),
        0
    );
    assert_eq!(
        empty_idx.before_gap(&footprint("v", "via1"), &footprint("row.upper", ""), None),
        0
    );

    for crowded in [false, true] {
        let rule = Clusters {
            pairs: pairs(),
            gaps: gaps(),
            tight: held(&[("u", "via1")]),
            before: before(crowded),
        };
        let idx = rule.index();
        let owners = ["u", "v", "w", "row.upper", "other"];
        let layers = ["", "m1", "via1", "via2"];
        let tight_cases: [Option<(&str, &str)>; 3] =
            [None, Some(("v", "via1")), Some(("w", "via1"))];
        for extra in tight_cases {
            let extra_set = match extra {
                Some(pair) => held(&[pair]),
                None => BTreeSet::new(),
            };
            for &oa in &owners {
                for &la in &layers {
                    let fa = footprint(oa, la);
                    for &ob in &owners {
                        for &lb in &layers {
                            let fb = footprint(ob, lb);
                            assert_eq!(
                                idx.gap(&fa, &fb, extra),
                                rule.gap(&fa, &fb, &extra_set),
                                "gap crowded={crowded} ({oa},{la}) ({ob},{lb}) {extra:?}"
                            );
                            assert_eq!(
                                idx.before_gap(&fa, &fb, extra),
                                rule.before_gap(&fa, &fb, &extra_set),
                                "before_gap crowded={crowded} ({oa},{la}) ({ob},{lb}) {extra:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
