// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Solved cut choices and site limits, with readable conditional bounds,
//! native-side controls and independently derived objective competitions.

use super::*;

fn choice_graph(choices: &[CutChoice]) -> graph_rust_proto::ledare::routing::Graph {
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
    graph_rust_proto::ledare::routing::Graph {
        nodes: choices
            .iter()
            .flat_map(|c| &c.members)
            .map(|(name, _)| Node {
                kind: Some(Kind::Via(Box::new(Via {
                    name: name.clone(),
                    bottom: "m1".into(),
                    top: "m3".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn mixed_site_counts_use_each_choices_number_of_kept_options() {
    let mut choices: Vec<_> = (0..5)
        .map(|i| choice(&format!("c{i}"), &[&format!("v{i}")], &ALL, &["via1"]))
        .collect();
    choices[4] = choice("binary", &["v4"], &[Some("x"), None], &["via1"]);
    for kept in [false, true] {
        // Four triples and a binary give 3^4*2=162, not 3^5=243.
        let Err(Error::Layout(text)) = site_picks(&choices, "mixed", kept) else {
            panic!("162 exceeds 81");
        };
        assert!(text.contains("162 combinations of their ways, more than 81"));
        for i in 0..4 {
            assert!(text.contains(&format!("v{i} (x, y, one cut)")));
        }
        assert!(text.contains("v4 (x, one cut)"));
        // Six binary choices give 2^6=64, so a counter that treats every
        // nonsingleton as three must not reject this legal collection.
        let binary: Vec<_> = (0..6)
            .map(|i| {
                choice(
                    &format!("b{i}"),
                    &[&format!("u{i}")],
                    &[Some("x"), None],
                    &["via1"],
                )
            })
            .collect();
        assert_eq!(
            site_picks(&binary, "binary", kept).unwrap().len(),
            2_usize.pow(6)
        );
    }
    // Restrictions change 3*3 to 3*2 only in the kept calculation.
    choices[1].left_out.insert(Way::Y);
    assert_eq!(
        site_picks(&choices[..2], "restricted", false)
            .unwrap()
            .len(),
        3 * 3
    );
    assert_eq!(
        site_picks(&choices[..2], "restricted", true).unwrap().len(),
        3 * 2
    );
    assert_eq!(
        site_picks(&choices[1..2], "one choice", true)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(site_picks(&[], "empty", false).unwrap(), vec![Pick::new()]);
}

#[test]
fn a_joint_site_accepts_81_ways_and_refuses_243_with_the_vias_and_remedy() {
    let choices: Vec<CutChoice> = (0..5)
        .map(|i| {
            choice(
                &format!("g{i}"),
                &[&format!("v{i}"), &format!("w{i}")],
                &ALL,
                &["via1"],
            )
        })
        .collect();
    for kept in [false, true] {
        // Four independent three-way choices have 3^4 = 81 assignments;
        // five have 3^5 = 243, beyond the documented joint-site limit.
        assert_eq!(
            site_picks(&choices[..4], "run", kept).unwrap().len(),
            3_usize.pow(4)
        );
        let Err(Error::Layout(text)) = site_picks(&choices, "run", kept) else {
            panic!("243 assignments must be refused");
        };
        let each = (0..5)
            .map(|i| format!("v{i}, w{i} (x, y, one cut)"))
            .collect::<Vec<_>>()
            .join("; ");
        let remedy = if kept {
            "state the rooms of some of their vias (two_cuts, single_cuts), which keep one way each"
        } else {
            "the bound reads every way of each, whatever is stated, so draw fewer vias' pads here, of fewer choices"
        };
        assert_eq!(
            text,
            format!(
                "run: the pads of 5 choices' vias meet here, whose bound couples 243 combinations of their ways, more than 81: {each}; {remedy}"
            )
        );
    }
    // Restrictions are applied before counting: twelve singleton choices
    // have 1^12 = 1 kept assignment, rather than 3^12 = 531441.
    let singles: Vec<CutChoice> = (0..12)
        .map(|i| CutChoice {
            left_out: BTreeSet::from([Way::X, Way::Y]),
            ..choice(&format!("v{i}"), &[&format!("v{i}")], &ALL, &["via1"])
        })
        .collect();
    assert_eq!(site_picks(&singles, "envelope", true).unwrap().len(), 1);
    assert!(matches!(
        site_picks(&singles, "envelope", false),
        Err(Error::Layout(_))
    ));
}

#[test]
fn a_joint_site_counts_groups_before_statements_split_their_choices() {
    let mut choices: Vec<CutChoice> = (0..4)
        .map(|i| {
            choice(
                &format!("v{i}"),
                &[&format!("v{i}"), &format!("w{i}")],
                &ALL,
                &["via1"],
            )
        })
        .collect();
    assert_eq!(free_picks(&choices, "run").unwrap().len(), 3_usize.pow(4));
    // Seven choices, five groups: the three split members still share one
    // way, so the refused product is 3^5, never 3^7.
    for name in ["v4", "w4", "x4"] {
        choices.push(CutChoice {
            free: "v4".into(),
            left_out: BTreeSet::from([Way::X, Way::Y]),
            ..choice(name, &[name], &ALL, &["via1"])
        });
    }
    let Err(Error::Layout(text)) = free_picks(&choices, "run") else {
        panic!("five independent groups exceed the limit");
    };
    // The refusal names the groups in the order of their first choices:
    // v0 to v3, then the group that v4 keys. Each is named by the vias of
    // all its choices, in turn, and by the ways that its picks read of its
    // first choice. The split's three choices have every way, so they meet
    // at each of them, whatever their statements leave out: x, y and one
    // cut. Before the solve, statements narrow nothing, so the remedy is to
    // draw fewer groups' pads, not to state rooms, which site_picks' kept
    // refusal suggests. The bound is the one "before the solve", which
    // site_picks' refusal ("whose bound couples") doesn't say.
    let each = (0..4)
        .map(|i| format!("v{i}, w{i} (x, y, one cut)"))
        .chain(["v4, w4, x4 (x, y, one cut)".to_string()])
        .collect::<Vec<_>>()
        .join("; ");
    assert_eq!(
        text,
        format!(
            "run: the pads of 5 groups' vias meet here, whose bound before the solve couples 243 combinations of their ways, more than 81: {each}; the bound reads every way of each group, whatever is stated, so draw fewer vias' pads here, of fewer groups"
        )
    );
}

#[test]
fn a_free_group_whose_choices_share_no_way_reads_each_combination_of_their_own() {
    // va and vb form one group without statements (both free "va"). The
    // draw pass left each choice at the ways it took: va at x or y, vb at
    // one cut. No way is common to both, so the group can't read them at
    // one way alike. It reads each combination of their own options
    // instead: va's option 0 (x) or 1 (y), each with vb's option 0 (one
    // cut), the last choice varying fastest. That gives [va:0, vb:0] and
    // [va:1, vb:0]. A reading that kept the common ways only would give
    // none. va's statement leaves y out, but the reading before the solve
    // takes every way, whatever is stated; a reading of the kept ways
    // would drop [va:1, vb:0].
    let va = CutChoice {
        free: "va".into(),
        left_out: BTreeSet::from([Way::Y]),
        ..choice("va", &["va"], &[Some("x"), Some("y")], &["via1"])
    };
    let vb = CutChoice {
        free: "va".into(),
        ..choice("vb", &["vb"], &[None], &["via1"])
    };
    let pick = |a: usize, b: usize| vec![("va".to_string(), a), ("vb".to_string(), b)];
    let choices = [va.clone(), vb.clone()];
    // One group, keyed by free, not one group per choice.
    assert_eq!(
        free_groups(&choices, "site").unwrap(),
        vec![(vec![va, vb], vec![pick(0, 0), pick(1, 0)])]
    );
    // A single group's combinations are its picks.
    assert_eq!(
        free_picks(&choices, "site").unwrap(),
        vec![pick(0, 0), pick(1, 0)]
    );
}

/// Solve b-a >= 5 with a difference conditional on both option 1s;
/// None bars that combination.
/// The other options have no stronger bound. Singletons are selected just
/// as open options are; no test depends on the rows' binary names or big-M.
fn joint_distance(
    taken: [usize; 2],
    kept: [&[usize]; 2],
    bound: Option<Wide>,
) -> Result<i128, Error> {
    let mut cs = Constraints::new(5, &[("a", 0)], metric::Native);
    cs.add("a", "b", 5, "one grid step", &[], "")?;
    cs.objective.insert("b".into(), 1);
    let mut rows = OptionRows::default();
    let mut out = Ordered::new();
    let mut binaries = Vec::new();
    let mut selecting = Vec::new();
    for (i, allowed) in kept.iter().enumerate() {
        let name = format!("c{}", i + 1);
        let mut options = Kept::new();
        for &k in *allowed {
            let binary = format!("take.{name}.{k}");
            if allowed.len() > 1 {
                binaries.push(binary.clone());
                selecting.push(row(
                    vec![(binary.clone(), 1)],
                    i128::from(k == taken[i]),
                    Some(i128::from(k == taken[i])),
                    "selected option",
                    &[],
                )?);
            }
            options.insert(k, (binary, vec![]));
        }
        out.insert(name, options);
    }
    let activating = vec![("c1".into(), 1), ("c2".into(), 1)];
    if let Some(bound) = bound {
        rows.joint.push((activating, vec![bound]));
    } else {
        rows.barred.push((activating, "native metal".into()));
    }
    selecting.extend(joint_rows(&mut cs, &rows, &out, 1000)?);
    cs.transient(selecting, &binaries, &[]);
    let solved: std::collections::HashMap<_, _> = cs.solve()?.into_iter().collect();
    Ok(solved["b"])
}

#[test]
fn a_joint_bound_holds_exactly_when_both_options_are_selected_including_singletons() {
    for kept in [
        [&[0, 1][..], &[0, 1][..]],
        [&[0, 1], &[1]],
        [&[0, 1], &[0]],
        [&[1], &[1]],
        [&[0], &[1]],
        [&[1], &[0]],
        [&[0], &[0]],
    ] {
        for &a in kept[0] {
            for &b in kept[1] {
                // Feasible interval: [190, box] if both activate, [5, box]
                // otherwise. Minimizing b with a=0 selects its lower end.
                let expected = if a == 1 && b == 1 { 190 } else { 5 };
                assert_eq!(
                    joint_distance([a, b], kept, Some(d("a", "b", 190, "both selected", &[]))),
                    Ok(expected)
                );
            }
        }
    }
}

#[test]
fn a_barred_joint_has_a_feasible_alternative_a_conflict_and_a_native_metal_refusal() {
    for taken in [[0, 0], [1, 0], [0, 1]] {
        assert_eq!(joint_distance(taken, [&[0, 1], &[0, 1]], None), Ok(5));
    }
    assert!(matches!(
        joint_distance([1, 1], [&[0, 1], &[0, 1]], None),
        Err(Error::Constraint(metric::Error::Constraint { .. }))
    ));
    assert_eq!(
        joint_distance([1, 1], [&[1], &[1]], None),
        Err(Error::Geometry("c1, c2: native metal".into()))
    );
}

#[test]
fn a_barred_singleton_names_its_native_metal_before_a_later_barred_pair() {
    let choices = [
        choice("fixed", &["v"], &[None], &["via1"]),
        choice("open", &["w"], &ALL, &["via1"]),
    ];
    let graph = choice_graph(&choices);
    let rows = OptionRows {
        by: ordered(vec![
            ("fixed".into(), vec![vec![]]),
            ("open".into(), vec![vec![], vec![], vec![]]),
        ]),
        barred: vec![
            (vec![("fixed".into(), 0)], "native metal".into()),
            (
                vec![("fixed".into(), 0), ("open".into(), 0)],
                "later pair".into(),
            ),
        ],
        ..Default::default()
    };
    let mut cs = Constraints::new(5, &[], metric::Native);
    // The first bar already forbids the fixed choice's only room. It
    // names that native obstruction, independently of the later pair.
    assert!(matches!(
        choose_cuts(&mut cs, &graph, &choices, &rows, &Ordered::new(), &[], 10000),
        Err(Error::Geometry(text)) if text == "fixed: native metal"
    ));
}

#[test]
fn a_positive_joint_self_difference_conflicts_only_when_activated() {
    for kept in [[&[0, 1][..], &[0, 1][..]], [&[0, 1], &[1]], [&[1], &[1]]] {
        for distance in [-5, 0, 5] {
            for &a in kept[0] {
                for &b in kept[1] {
                    let found =
                        joint_distance([a, b], kept, Some(d("b", "b", distance, "self", &[])));
                    // b-b=0: only 0>=5 with both activators selected is false.
                    if distance > 0 && [a, b] == [1, 1] {
                        assert!(matches!(
                            found,
                            Err(Error::Constraint(metric::Error::Constraint { .. }))
                        ));
                    } else {
                        assert_eq!(found, Ok(5));
                    }
                }
            }
        }
    }
}

#[test]
fn ordinary_options_keep_the_strongest_parallel_bound_and_relax_the_other_way() {
    let c = choice("c", &["v"], &[Some("x"), None], &["via1"]);
    let graph = choice_graph(std::slice::from_ref(&c));
    for reverse in [false, true] {
        let mut parallel = vec![
            d("a", "b", 200, "weak", &[]),
            d("a", "b", 260, "strong", &[]),
        ];
        if reverse {
            parallel.reverse();
        }
        parallel.push(d("$row.r", "height", 23, "off-grid height", &[]));
        let rows = OptionRows {
            by: ordered(vec![(
                "c".into(),
                vec![
                    parallel,
                    vec![
                        d("b", "a", 7, "opposite", &[]),
                        d("a", "a", -5, "tautology", &[]),
                    ],
                ],
            )]),
            ..Default::default()
        };
        for selected in [0, 1] {
            let mut cs = Constraints::new(5, &[("a", 0), ("$row.r", 100)], metric::Native);
            cs.add("$row.r", "height", 5, "base height", &[], "")
                .unwrap();
            cs.objective.insert("height".into(), 1);
            cs.objective
                .insert("b".into(), if selected == 0 { 1 } else { -1 });
            let decision = choose_cuts(
                &mut cs,
                &graph,
                std::slice::from_ref(&c),
                &rows,
                &Ordered::new(),
                &[],
                10000,
            )
            .unwrap();
            let binary = &decision.options.get("c").unwrap().get(&selected).unwrap().0;
            cs.add("$zero", binary, 5, "select this option", &[], "")
                .unwrap();
            let solved: std::collections::HashMap<_, _> = cs.solve().unwrap().into_iter().collect();
            // a=0. Selected x gives b>=max(200,260)=260 in either row
            // order, and height>=100+ceil(23/5)*5=125. The other option
            // gives b<=-ceil(7/5)*5=-10, relaxing both x bounds and the
            // conditional height, whose base minimum is 100+5=105.
            assert_eq!(
                (solved["b"], solved["height"]),
                if selected == 0 {
                    (260, 125)
                } else {
                    (-10, 105)
                }
            );
        }
    }
}

#[test]
fn unequal_connection_and_line_end_costs_choose_the_cheaper_group() {
    for line_ends in [false, true] {
        for stacked in [false, true] {
            let ways = if line_ends {
                [Some("x"), Some("y")]
            } else {
                [Some("x"), None]
            };
            let mut choices = vec![
                choice("light", &["l"], &ways, &["via1"]),
                if stacked {
                    choice("heavy", &["h"], &ways, &["via1", "via2"])
                } else {
                    choice("heavy", &["h", "i"], &ways, &["via1"])
                },
            ];
            if line_ends {
                for c in &mut choices {
                    c.line = Some("x".into());
                }
            }
            let graph = choice_graph(&choices);
            let rows = OptionRows {
                by: ordered(
                    choices
                        .iter()
                        .map(|c| (c.name.clone(), vec![vec![], vec![]]))
                        .collect(),
                ),
                barred: vec![(
                    vec![("light".into(), 0), ("heavy".into(), 0)],
                    "not both x".into(),
                )],
                ..Default::default()
            };
            let mut cs = Constraints::new(5, &[], metric::Native);
            let decision = choose_cuts(
                &mut cs,
                &graph,
                &choices,
                &rows,
                &Ordered::new(),
                &[],
                10000,
            )
            .unwrap();
            let levels: Vec<_> = decision
                .levels
                .iter()
                .map(|(n, ts)| (n.clone(), ts.iter().map(|(n, c)| (n.clone(), *c)).collect()))
                .collect();
            let preference: Vec<_> = decision
                .preference
                .iter()
                .map(|(n, c)| (n.clone(), *c))
                .collect();
            let solved: std::collections::HashMap<_, _> = cs
                .decide(&levels, &preference, &decision.ties, false)
                .unwrap()
                .into_iter()
                .collect();
            // Feasible (light,heavy) option pairs: (0,1), (1,0), (1,1).
            // Their costs are 2,1,3: heavy has two connections/line ends
            // through two members or two cut layers. Choose (1,0).
            // Counting once per group ties the first two and the earlier
            // light group's graph tie incorrectly selects (0,1).
            for (name, selected) in [("light", 1), ("heavy", 0)] {
                let options = decision.options.get(name).unwrap();
                assert_ne!(
                    solved[&options.get(&selected).unwrap().0],
                    0,
                    "line_ends={line_ends}, stacked={stacked}"
                );
            }
        }
    }
}

#[test]
fn dropped_and_stated_rooms_keep_singleton_bounds_or_name_the_native_refusal() {
    let c = choice("c", &["v"], &[Some("x"), None], &["via1"]);
    let graph = choice_graph(std::slice::from_ref(&c));
    for stated in [false, true] {
        for all_dropped in [false, true] {
            let c = CutChoice {
                left_out: if stated {
                    BTreeSet::from([Way::One])
                } else {
                    BTreeSet::new()
                },
                ..c.clone()
            };
            let mut dropped = if stated {
                Ordered::new()
            } else {
                ordered(vec![(1, "one blocked".into())])
            };
            if all_dropped {
                dropped.insert(0, "x blocked".into());
            }
            let rows = OptionRows {
                by: ordered(vec![(
                    "c".into(),
                    vec![vec![d("a", "b", 15, "singleton", &[])], vec![]],
                )]),
                dropped: ordered(vec![("c".into(), dropped)]),
                ..Default::default()
            };
            let mut cs = Constraints::new(5, &[("a", 0)], metric::Native);
            cs.objective.insert("b".into(), 1);
            let found = choose_cuts(&mut cs, &graph, &[c], &rows, &Ordered::new(), &[], 10000);
            if all_dropped {
                let Err(Error::Geometry(text)) = found else {
                    panic!("no room remains");
                };
                assert!(text.contains("c: native metal rules out every room for its cuts"));
                assert!(text.contains("x blocked"));
                assert_eq!(text.contains("one blocked"), !stated);
            } else {
                found.unwrap();
                let solved: std::collections::HashMap<_, _> =
                    cs.solve().unwrap().into_iter().collect();
                // Only x remains; its unconditional b-a>=15 has minimum 15.
                assert_eq!(solved["b"], 15);
            }
        }
    }
}

#[test]
fn near_sides_keep_the_held_inactive_singleton_and_second_obstacle_controls() {
    for room in [Way::X, Way::One] {
        for case in ["held", "one side", "two obstacles", "all impossible"] {
            let solve = || -> Result<i128, Error> {
                let c = CutChoice {
                    left_out: BTreeSet::from([if room == Way::X { Way::One } else { Way::X }]),
                    ..choice("c", &["v"], &[Some("x"), None], &["via1"])
                };
                let graph = choice_graph(std::slice::from_ref(&c));
                let rows = OptionRows {
                    by: ordered(vec![("c".into(), vec![vec![], vec![]])]),
                    ..Default::default()
                };
                let pair = |sides| NearPair {
                    via: "v".into(),
                    ways: BTreeSet::from([Way::X]),
                    sides,
                    why: "near native metal".into(),
                    layer: "m1".into(),
                    other: None,
                    base: None,
                    open: Vec::new(),
                    stated: false,
                };
                let mut found = vec![pair(match case {
                    "held" => vec![d("v.x", "v.x", -5, "already held", &[])],
                    "all impossible" => vec![d("v.x", "v.x", 5, "impossible", &[])],
                    _ => vec![
                        d("v.x", "v.x", 5, "impossible", &[]),
                        d("$zero", "v.x", 100, "remaining side", &[]),
                    ],
                })];
                if case == "two obstacles" {
                    found.push(pair(vec![d("$zero", "v.x", 200, "second obstacle", &[])]));
                }
                let mut cs = Constraints::new(5, &[], metric::Native);
                cs.add("$zero", "v.x", 0, "available interval", &[], "")?;
                cs.add("v.x", "$zero", -300, "available interval", &[], "")?;
                cs.objective.insert("v.x".into(), 1);
                // Each pair with the sides that the differences leave it,
                // as the discovery problem finds them: none where one holds
                // wherever v stands.
                let mut near = Vec::new();
                for p in found {
                    if let Some(p) = sides::opened(&mut cs, p).expect("its sides") {
                        near.push(p);
                    }
                }
                choose_cuts(&mut cs, &graph, &[c], &rows, &Ordered::new(), &near, 10000)?;
                let solved: std::collections::HashMap<_, _> = cs.solve()?.into_iter().collect();
                Ok(solved["v.x"])
            };
            // The one-cut room activates no larger-pad side. At x, a
            // tautology holds everywhere, a positive self-bound nowhere;
            // the surviving side requires x>=100, or x>=max(100,200)
            // with the second obstacle. The singleton must take that side.
            let found = solve();
            if room == Way::X && case == "all impossible" {
                assert!(matches!(
                    found,
                    Err(Error::Constraint(metric::Error::Constraint { .. }))
                ));
            } else {
                let expected = if room == Way::One || case == "held" {
                    0
                } else if case == "one side" {
                    100
                } else {
                    200
                };
                assert_eq!(found, Ok(expected), "{room:?} {case}");
            }
        }
    }
}

#[test]
fn line_ends_precede_axis_preference_and_graph_order_breaks_the_remaining_tie() {
    for line in [None, Some("x")] {
        for axis in [None, Some("y")] {
            let c = CutChoice {
                axis: axis.map(String::from),
                line: line.map(String::from),
                ..choice("c", &["v"], &ALL, &["via1"])
            };
            let graph = choice_graph(std::slice::from_ref(&c));
            let rows = OptionRows {
                by: ordered(vec![("c".into(), vec![vec![], vec![], vec![]])]),
                ..Default::default()
            };
            let mut cs = Constraints::new(5, &[], metric::Native);
            let decision =
                choose_cuts(&mut cs, &graph, &[c], &rows, &Ordered::new(), &[], 10000).unwrap();
            let levels: Vec<_> = decision
                .levels
                .iter()
                .map(|(n, t)| (n.clone(), t.iter().map(|(n, c)| (n.clone(), *c)).collect()))
                .collect();
            let preference: Vec<_> = decision
                .preference
                .iter()
                .map(|(n, c)| (n.clone(), *c))
                .collect();
            let solved: std::collections::HashMap<_, _> = cs
                .decide(&levels, &preference, &decision.ties, false)
                .unwrap()
                .into_iter()
                .collect();
            // One cut costs 1, x/y cost 0. With line=x, y costs a line
            // end, so x wins even against axis=y. Otherwise axis=y wins;
            // with neither, the first room x wins the graph-order tie.
            let selected = usize::from(line.is_none() && axis.is_some());
            assert_ne!(
                solved[&decision.options.get("c").unwrap().get(&selected).unwrap().0],
                0
            );
        }
    }
}
