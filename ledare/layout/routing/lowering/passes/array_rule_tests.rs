// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Small cut clouds derived from the array count, extent, closing and clearance rules.

#[path = "../testing/request_testing.rs"]
mod request_testing;

use super::*;

const LAYER: &str = "via2";
const SIZE: i64 = 260;
const SPACE: i64 = 260;
const ARRAY: i64 = 360;
const REACH: i64 = 400;
const PAST: i128 = 405;

fn tech() -> Tech {
    Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules")
}

/// The cut pitch is its size plus its edge-to-edge space.
fn grid(x: i64, y: i64, columns: i64, rows: i64, space: i64) -> Vec<(i64, i64)> {
    (0..columns)
        .flat_map(|i| (0..rows).map(move |j| (x + i * (SIZE + space), y + j * (SIZE + space))))
        .collect()
}

fn cuts(corners: &[(i64, i64)]) -> Vec<(String, Shape)> {
    corners
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            (
                format!("v{i}"),
                Shape::new(LAYER, Rect::new(x, y, x + SIZE, y + SIZE), "a"),
            )
        })
        .collect()
}

fn block(owner: &str, layer: &str, corners: Vec<(i64, i64)>) -> Vec<(String, Shape)> {
    cuts(&corners)
        .into_iter()
        .map(|(_, mut s)| {
            s.layer = layer.into();
            (owner.into(), s)
        })
        .collect()
}

/// Four 2 x 2 owners, each 780 nm across, facing across `gap`.
fn square(layer: &str, gap: i64) -> Vec<(String, Shape)> {
    let pitch = 2 * SIZE + SPACE + gap;
    [(0, 0), (pitch, 0), (0, pitch), (pitch, pitch)]
        .into_iter()
        .enumerate()
        .flat_map(|(i, (x, y))| block(&format!("v{i}"), layer, grid(x, y, 2, 2, SPACE)))
        .collect()
}

fn shapes(cuts: &[(String, Shape)]) -> Vec<Shape> {
    cuts.iter().map(|(_, s)| s.clone()).collect()
}

fn gaps(
    tech: &Tech,
    cuts: &[(String, Shape)],
    old: &[&str],
) -> BTreeMap<(String, BTreeSet<String>), i128> {
    cluster_gaps(tech, cuts, &old.iter().map(|s| s.to_string()).collect())
        .expect("the cut reading")
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect()
}

fn expected(
    layer: &str,
    pairs: &[(&str, &str)],
    gap: i128,
) -> BTreeMap<(String, BTreeSet<String>), i128> {
    pairs
        .iter()
        .map(|&(a, b)| ((layer.into(), BTreeSet::from([a.into(), b.into()])), gap))
        .collect()
}

fn fault(tech: &Tech, cuts: &[(String, Shape)], before: &[Shape]) -> String {
    match check_clusters(tech, cuts, before) {
        Err(Error::Metric(metric::Error::Fault(text))) => text,
        other => panic!("expected the realized-array fault, got {other:?}"),
    }
}

#[test]
fn four_grouped_blocks_hold_all_six_pairs_on_each_governed_layer() {
    let tech = tech();
    for layer in ["via1", "via2", "via3"] {
        // 4 owners x 4 cuts = 16; facing blocks join at reach=400.
        // Their own 260-nm gaps are below 360, so all C(4,2)=6 owner
        // pairs (including the diagonal pairs within reach both ways)
        // need reach + grid = 400 + 5, rather than array space.
        let pairs = [
            ("v0", "v1"),
            ("v0", "v2"),
            ("v0", "v3"),
            ("v1", "v2"),
            ("v1", "v3"),
            ("v2", "v3"),
        ];
        assert_eq!(
            gaps(&tech, &square(layer, REACH), &[]),
            expected(layer, &pairs, PAST)
        );
        // At 405, 450 and 600 each closing has only 4 cuts, below 16.
        for gap in [405, 450, 600] {
            assert!(gaps(&tech, &square(layer, gap), &[]).is_empty());
        }
    }
}

#[test]
fn two_spaced_arrays_require_only_their_array_space() {
    let tech = tech();
    let edge = 4 * SIZE + 3 * ARRAY;
    for gap in [300, ARRAY] {
        let mut cloud = block("a", LAYER, grid(0, 0, 4, 4, ARRAY));
        cloud.extend(block("b", LAYER, grid(0, edge + gap, 4, 4, ARRAY)));
        // Each owner keeps 360 internally. At 300 the only owner pair
        // therefore needs 360; at 360 no cut is under the array space.
        let want = if gap < ARRAY {
            expected(LAYER, &[("a", "b")], ARRAY.into())
        } else {
            BTreeMap::new()
        };
        assert_eq!(gaps(&tech, &cloud, &[]), want);
        if gap == ARRAY {
            check_clusters(&tech, &cloud, &[]).expect("360 is legal");
        } else {
            assert!(fault(&tech, &cloud, &[]).contains("['a', 'b'], 360"));
        }
    }
}

#[test]
fn a_thin_joined_cluster_is_stricter_than_the_decks() {
    let tech = tech();
    let arm = 2 * SIZE + SPACE;
    let mut cloud = block("a", LAYER, grid(0, 0, 2, 8, SPACE));
    cloud.extend(block("b", LAYER, grid(arm + 300, 0, 6, 2, SPACE)));
    // 16+12 cuts, spans 3940 x 3900, meet both 1820-nm extents.
    // The arms face at 300<=400; both contain 260-nm gaps, hence 405.
    assert_eq!(
        gaps(&tech, &cloud, &[]),
        expected(LAYER, &[("a", "b")], PAST)
    );
    // Neither 780-nm arm contains a 4 x 4 core or a 1860-wide band.
    // The decks leave these narrow arms alone, unlike the stricter rule.
    assert!(
        unspaced_arrays(&tech, &shapes(&cloud), &[])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_diagonal_neighbour_keeps_corner_to_corner_space() {
    let tech = tech();
    let edge = 4 * SIZE + 3 * ARRAY;
    let mut cloud = block("a", "via1", grid(0, 0, 4, 4, ARRAY));
    cloud.extend(block("b", "via1", vec![(edge + 250, edge + 255)]));
    // 250^2 + 255^2 = 127525 < 360^2 = 129600. Neither owner is
    // internally crowded, so the one pair needs 360, not reach+grid.
    assert_eq!(
        gaps(&tech, &cloud, &[]),
        expected("via1", &[("a", "b")], ARRAY.into())
    );
    assert_eq!(
        unspaced_arrays(&tech, &shapes(&cloud), &[]).unwrap().len(),
        1
    );
}

#[test]
fn the_final_check_keeps_legal_diagonals_when_array_space_equals_reach() {
    let mut descriptor = request_testing::descriptor("gf180mcuD");
    descriptor
        .layout
        .get_or_insert_default()
        .cuts
        .iter_mut()
        .find(|c| c.name == LAYER)
        .unwrap()
        .array_space_nm = REACH;
    let tech = Tech::new(descriptor).unwrap();
    let edge = 4 * SIZE + 3 * 300;
    let mut corners = grid(0, 0, 4, 4, 300);
    corners.push((edge + 300, edge + 300));
    let cloud = cuts(&corners);
    // The 4 x 4 grid closes into an array. Each cut has its own owner,
    // so no owner is crowded and each required gap is space=reach=400.
    // Only its 2*4*3 orthogonal neighbours violate that gap: 300<400.
    // Diagonal neighbours, including v15/v16 at the array's corner, are
    // legal since 300^2+300^2=180000 > 400^2=160000. At gap==reach the
    // final check must compare Euclidean distances, not the two gaps.
    let mut pairs = BTreeSet::new();
    for i in 0..4 {
        for j in 0..4 {
            for (di, dj) in [(1, 0), (0, 1)] {
                if i + di < 4 && j + dj < 4 {
                    let owners = BTreeSet::from([
                        format!("v{}", 4 * i + j),
                        format!("v{}", 4 * (i + di) + j + dj),
                    ]);
                    let owners: Vec<_> = owners.iter().map(|v| quoted(v)).collect();
                    pairs.insert(format!("('{LAYER}', [{}], {REACH})", owners.join(", ")));
                }
            }
        }
    }
    let pairs: Vec<_> = pairs.into_iter().collect();
    let text = fault(&tech, &cloud, &[]);
    assert!(text.ends_with(&format!("[{}]", pairs.join(", "))), "{text}");
}

#[test]
fn the_minimum_count_and_both_extents_are_required() {
    let mut descriptor = request_testing::descriptor("gf180mcuD");
    let mut cloud = block("a", LAYER, grid(0, 0, 4, 2, SPACE));
    cloud.extend(block("b", LAYER, grid(0, 2 * (SIZE + SPACE), 4, 2, SPACE)));
    // Two 4 x 2 blocks give 16 cuts and span 4*260+3*260=1820
    // on both axes: exactly the minimum extent. Both tight => 405.
    assert_eq!(
        gaps(&tech(), &cloud, &[]),
        expected(LAYER, &[("a", "b")], PAST)
    );
    // Raising the minimum extent by one grid step rejects that same cloud.
    for cut in &mut descriptor.layout.get_or_insert_default().cuts {
        if cut.name == LAYER {
            cut.array_extent_nm = 1825;
        }
    }
    assert!(gaps(&Tech::new(descriptor).unwrap(), &cloud, &[]).is_empty());
    for short_x in [false, true] {
        let corners: Vec<_> = (0..4)
            .flat_map(|i| {
                (0..4).map(move |j| {
                    (
                        i * (SIZE + if short_x { 250 } else { 260 }),
                        j * (SIZE + if short_x { 260 } else { 250 }),
                    )
                })
            })
            .collect();
        // 16 cuts and a 1820-nm span on one axis are insufficient when
        // the other spans 4*260+3*250=1790<1820, in either orientation.
        assert!(gaps(&tech(), &cuts(&corners), &[]).is_empty());
    }
    // Removing one corner leaves 15<16, irrespective of the extent.
    cloud.pop();
    assert!(gaps(&tech(), &cloud, &[]).is_empty());
}

#[test]
fn diagonal_blocks_and_checkerboard_cuts_do_not_close_into_an_array() {
    let tech = tech();
    let mut cloud = block("a", LAYER, grid(0, 0, 2, 4, SPACE));
    cloud.extend(block("b", LAYER, grid(780 + 300, 1820 + 300, 2, 4, SPACE)));
    // The two 8-cut blocks face on neither axis. Closing leaves two
    // components of 8 even though their grown corner squares overlap.
    assert!(gaps(&tech, &cloud, &[]).is_empty());
    let checker: Vec<_> = (0..8)
        .flat_map(|i| (0..8).filter_map(move |j| ((i + j) % 2 == 0).then_some((i * 510, j * 510))))
        .collect();
    // All 32 cuts touch other cuts only diagonally. Shrinking the grown
    // union removes those corner bridges, leaving single-cut components.
    assert!(gaps(&tech, &cuts(&checker), &[]).is_empty());
}

#[test]
fn mixed_arrays_never_impose_old_old_obligations() {
    let tech = tech();
    let cloud = square("via1", REACH);
    let mixed: Vec<_> = cloud
        .iter()
        .map(|(o, s)| {
            (
                if o == "v2" || o == "v3" {
                    "before".into()
                } else {
                    o.clone()
                },
                s.clone(),
            )
        })
        .collect();
    // 8 old + 4 + 4 routed cuts make 16. Of the three owners all
    // pairs involve routing; each is tight and therefore needs 405.
    assert_eq!(
        gaps(&tech, &mixed, &["before"]),
        expected(
            "via1",
            &[("before", "v0"), ("before", "v1"), ("v0", "v1")],
            PAST
        )
    );
    // With three distinct old owners only their pairs with v0 remain.
    assert_eq!(
        gaps(&tech, &cloud, &["v1", "v2", "v3"]),
        expected("via1", &[("v0", "v1"), ("v0", "v2"), ("v0", "v3")], PAST)
    );
    let before: Vec<_> = cloud
        .iter()
        .filter(|(o, _)| o == "v2" || o == "v3")
        .map(|(_, s)| s.clone())
        .collect();
    let routed: Vec<_> = cloud
        .into_iter()
        .filter(|(o, _)| o == "v0" || o == "v1")
        .collect();
    // The connected old row is named by its first cut at (0,1180).
    // That group completes the array; without it there are only 8 cuts.
    let text = fault(&tech, &routed, &before);
    for pair in [
        "['the cuts drawn before at (0, 1.18) um', 'v0']",
        "['the cuts drawn before at (0, 1.18) um', 'v1']",
        "['v0', 'v1']",
    ] {
        assert!(text.contains(&format!("{pair}, 405")), "{text}");
    }
    assert_eq!(text.matches(", 405)").count(), 3);
    check_clusters(&tech, &routed, &[]).expect("8 cuts do not form an array");
}

#[test]
fn previous_groups_are_named_by_their_first_place_including_upper_members() {
    let tech = tech();
    let edge = 4 * SIZE + 3 * ARRAY;
    let mut before = shapes(&block("", LAYER, grid(0, 0, 4, 4, ARRAY)));
    before.extend(shapes(&block("", LAYER, grid(edge + 450, 0, 4, 4, ARRAY))));
    let upper = Shape::new(
        LAYER,
        Rect::new(0, edge + REACH, SIZE, edge + REACH + SIZE),
        "a",
    );
    before.push(upper.clone());
    before.reverse();
    let named = named_before(&tech, &before).unwrap();
    // 450>reach separates the groups. The upper cut faces the first
    // array at exactly reach=400, so belongs to its (0,0) group.
    let a = "the cuts drawn before at (0, 0) um";
    let b = "the cuts drawn before at (2.57, 0) um";
    assert_eq!(
        named
            .iter()
            .map(|(o, _)| o.as_str())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([a, b])
    );
    assert_eq!(named.iter().filter(|(o, _)| o == a).count(), 16 + 1);
    assert_eq!(named.iter().filter(|(o, _)| o == b).count(), 16);
    assert_eq!(named.iter().find(|(_, s)| s == &upper).unwrap().0, a);
}

#[test]
fn an_old_array_refuses_a_routed_cut_under_360_and_accepts_360() {
    let tech = tech();
    let edge = 4 * SIZE + 3 * ARRAY;
    let before = shapes(&block("", "via1", grid(0, 0, 4, 4, ARRAY)));
    for gap in [350, 360] {
        let routed = block("v", "via1", vec![(edge + gap, 0)]);
        let problems = unspaced_arrays(&tech, &shapes(&routed), &before).unwrap();
        // Only the lower-right old cut faces v within array space:
        // distance=gap; every other cut has another 620-nm pitch offset.
        if gap < ARRAY {
            assert_eq!(problems.len(), 1);
            assert!(problems[0].contains("stand 0.35 um apart"));
            assert!(
                fault(&tech, &routed, &before)
                    .contains("['the cuts drawn before at (0, 0) um', 'v'], 360")
            );
        } else {
            assert!(problems.is_empty());
            check_clusters(&tech, &routed, &before).expect("exact array space");
        }
    }
}

#[test]
fn adding_the_sixteenth_cut_makes_every_under_space_edge_new() {
    let tech = tech();
    let cloud = shapes(&block("", "via1", grid(0, 0, 4, 4, SPACE)));
    let far = Shape::new("via1", Rect::new(1820 + 405, 0, 2080 + 405, SIZE), "a");
    // The old-only array's violations already existed; a cut beyond
    // reach creates no new under-space pair.
    assert!(unspaced_arrays(&tech, &[far], &cloud).unwrap().is_empty());
    let problems = unspaced_arrays(&tech, &cloud[15..], &cloud[..15]).unwrap();
    let mut want = BTreeSet::new();
    for i in 0..4 {
        for j in 0..4 {
            for (di, dj) in [(1, 0), (0, 1)] {
                if i + di >= 4 || j + dj >= 4 {
                    continue;
                }
                let a = Rect::new(i * 520, j * 520, i * 520 + SIZE, j * 520 + SIZE);
                let b = Rect::new(
                    (i + di) * 520,
                    (j + dj) * 520,
                    (i + di) * 520 + SIZE,
                    (j + dj) * 520 + SIZE,
                );
                // Only horizontal/vertical neighbours are under 360:
                // 260<360, but a diagonal has 2*260^2>360^2.
                // There were no array pairs at all with only 15 cuts,
                // so all 4*3 + 4*3 edges, including old/old, are new.
                want.insert(format!("via1: {a} and {b} stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um"));
            }
        }
    }
    assert_eq!(problems.len(), want.len());
    assert_eq!(problems.into_iter().collect::<BTreeSet<_>>(), want);
}

#[test]
fn absent_array_rules_and_contacts_impose_no_array_clearance() {
    let sky = Tech::new(request_testing::descriptor("sky130A")).unwrap();
    // The same count and geometry cannot activate a rule the descriptor
    // does not declare. Contacts belong to row placement, not this rule.
    for (tech, layer) in [(&sky, "via1"), (&tech(), "contact")] {
        let cloud = square(layer, 100);
        assert!(gaps(tech, &cloud, &[]).is_empty());
        check_clusters(tech, &cloud, &[]).unwrap();
        assert!(
            unspaced_arrays(tech, &shapes(&cloud), &[])
                .unwrap()
                .is_empty()
        );
    }
}

fn footprints(owner: &str, corners: Vec<(i64, i64)>) -> Vec<Footprint> {
    block(owner, LAYER, corners)
        .iter()
        .map(|(_, s)| placing::at(owner, owner, s, BTreeSet::from([owner.into()])))
        .collect()
}

fn one(owner: &str) -> Vec<Footprint> {
    footprints(owner, vec![(-SIZE / 2, -SIZE / 2)])
}

fn earlier(owner: &str, corners: Vec<(i64, i64)>) -> Vec<(Footprint, Shape)> {
    block(owner, LAYER, corners)
        .into_iter()
        .map(|(_, s)| (placing::fixed(owner, &s), s))
        .collect()
}

fn hold(c: &mut Constraints<metric::Native>, owner: &str, x: i64) {
    for (axis, n) in [("x", x), ("y", SIZE / 2)] {
        let variable = format!("{owner}.{axis}");
        c.add("$zero", &variable, n.into(), "placed", &[], "")
            .unwrap();
        c.add(&variable, "$zero", -i128::from(n), "placed", &[], "")
            .unwrap();
    }
}

#[test]
fn an_unproven_or_at_reach_via_is_held_but_a_proven_far_via_is_not() {
    let tech = tech();
    let edge = 4 * SIZE + 3 * ARRAY;
    let before = earlier("arr", grid(0, 0, 4, 4, ARRAY));
    for gap in [None, Some(REACH), Some(REACH + tech.grid())] {
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        if let Some(gap) = gap {
            // A one-cut room grows on each side by ceil((260+260)/2)
            // =260; its centre must stand another half cut (130) away.
            hold(&mut c, "v", edge + gap + 260 + SIZE / 2);
        }
        let found = array_rule(&tech, &mut c, &one("v"), &before).unwrap();
        let mut want = BTreeMap::new();
        if gap != Some(405) {
            want.insert(
                ("v".into(), LAYER.into()),
                Before {
                    holders: BTreeSet::from(["arr".into()]),
                    crowded: false,
                },
            );
        }
        // No proof of 405 clearance (including exactly 400) means held.
        assert_eq!(
            found
                .before
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<BTreeMap<_, _>>(),
            want
        );
        assert!(found.pairs.is_empty());
        assert_eq!(found.gaps.get(LAYER), Some(&(ARRAY, PAST)));
    }
}

#[test]
fn a_singleton_500_from_an_array_is_grown_only_when_routed() {
    let tech = tech();
    let edge = 4 * SIZE + 3 * SPACE;
    let array: Vec<_> = block("arr", LAYER, grid(0, 0, 4, 4, SPACE))
        .iter()
        .map(|(_, s)| placing::fixed("arr", s))
        .collect();
    let singleton = Shape::new(
        LAYER,
        Rect::new(edge + 500, 0, edge + 500 + SIZE, SIZE),
        "a",
    );
    let placed = placing::fixed("v", &singleton);
    for old in [false, true] {
        let mut routed = array.clone();
        let before = if old {
            vec![(placed.clone(), singleton.clone())]
        } else {
            routed.push(placed.clone());
            Vec::new()
        };
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let found = array_rule(&tech, &mut c, &routed, &before).unwrap();
        // A routed one-cut room grows by ceil((260+260)/2)=260 per
        // side: its 500-nm gap becomes 240<=400, selecting arr/v.
        // arr's own 260<360 gaps make that pair require 400+5=405.
        // Previous geometry has no larger room: 500>400 proves it
        // beyond reach, so neither a routed pair nor an old holder is
        // selected. Growing the old singleton would wrongly hold arr.
        let want = if old {
            BTreeSet::new()
        } else {
            BTreeSet::from([(LAYER.into(), BTreeSet::from(["arr".into(), "v".into()]))])
        };
        assert_eq!(found.pairs, want, "old={old}");
        assert!(found.before.is_empty(), "old={old}: {:?}", found.before);
        assert_eq!(found.gaps.get(LAYER), Some(&(ARRAY, PAST)));
    }
}

#[test]
fn crowded_old_arrays_select_past_reach_while_sparse_groups_select_nothing() {
    let tech = tech();
    let full = grid(0, 0, 4, 4, SPACE);
    let diagonal: Vec<_> = full.iter().copied().filter(|(x, y)| x == y).collect();
    let rim: Vec<_> = full
        .iter()
        .copied()
        .filter(|(x, y)| *x == 0 || *y == 0 || *x == 1560 || *y == 1560)
        .collect();
    for (corners, crowded) in [
        (full, Some(true)),
        (diagonal, None),
        (rim, None),
        (grid(0, 0, 2, 1, SPACE), None),
    ] {
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let before = earlier("arr", corners);
        let found = array_rule(&tech, &mut c, &one("v"), &before).unwrap();
        // 16 cuts at 260 form a crowded array. The 4 diagonal, 12 rim
        // and 2 row cuts are below 16; a one-cut via supplies no block.
        let want = crowded.map(|crowded| Before {
            holders: BTreeSet::from(["arr".into()]),
            crowded,
        });
        assert_eq!(found.before.get(&("v".into(), LAYER.into())), want.as_ref());
        assert_eq!(found.before.len(), usize::from(want.is_some()));
        // A crowded group requires reach+grid=405, not array space=360;
        // a group that is not selected imposes no additional array gap.
        assert_eq!(
            found.before_gap(&one("v")[0], &before[0].0, &BTreeSet::new()),
            if crowded.is_some() { PAST } else { 0 }
        );
        assert!(found.pairs.is_empty());
    }
}

#[test]
fn old_blocks_complete_routed_blocks_but_old_arrays_are_never_held_apart() {
    let tech = tech();
    let mut routed = footprints("v", grid(0, 0, 2, 2, SPACE));
    routed.extend(footprints("w", grid(0, 0, 2, 2, SPACE)));
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let found = array_rule(
        &tech,
        &mut c,
        &routed,
        &earlier("blk", grid(0, 0, 2, 4, SPACE)),
    )
    .unwrap();
    // 4+4+8=16 in a potentially joined block component: one routed pair
    // and each routed via against the crowded old block, no other pairs.
    assert_eq!(
        found.pairs,
        BTreeSet::from([(LAYER.into(), BTreeSet::from(["v".into(), "w".into()]))])
    );
    for owner in ["v", "w"] {
        assert_eq!(
            found.before.get(&(owner.into(), LAYER.into())),
            Some(&Before {
                holders: BTreeSet::from(["blk".into()]),
                crowded: true
            })
        );
    }
    assert_eq!(found.before.len(), 2);
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    assert!(
        array_rule(&tech, &mut c, &routed, &[])
            .unwrap()
            .pairs
            .is_empty()
    ); // 4+4<16.
    let mut old = earlier("a", grid(0, 0, 4, 4, ARRAY));
    old.extend(earlier("b", grid(4000, 0, 4, 4, ARRAY)));
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let found = array_rule(&tech, &mut c, &one("v"), &old).unwrap();
    // v has no position constraint and can approach either array; the
    // old arrays are not placed by routing, so no old/old pair is held.
    assert!(found.pairs.is_empty());
    assert_eq!(found.before.len(), 1);
    assert_eq!(
        found.before.get(&("v".into(), LAYER.into())),
        Some(&Before {
            holders: BTreeSet::from(["a".into(), "b".into()]),
            crowded: false
        })
    );
}

#[test]
fn reach_plus_grid_is_checked_at_the_message_boundary_with_or_without_old_cuts() {
    for old in [false, true] {
        for reach in [i64::MAX - 5, i64::MAX - 4] {
            let mut descriptor = request_testing::descriptor("gf180mcuD");
            descriptor
                .layout
                .get_or_insert_default()
                .cuts
                .iter_mut()
                .find(|c| c.name == LAYER)
                .unwrap()
                .array_reach_nm = reach;
            let tech = Tech::new(descriptor).unwrap();
            let before = if old {
                earlier("arr", vec![(2000, 0)])
            } else {
                Vec::new()
            };
            let mut c = Constraints::new(tech.grid(), &[], metric::Native);
            let found = array_rule(&tech, &mut c, &one("v"), &before).unwrap();
            // No 16-cut component, so no array order can overflow before
            // the carried selection gap is encoded: MAX-5+5=MAX holds;
            // MAX-4+5=MAX+1 is the first message refusal, old cut or not.
            let past = i128::from(reach) + i128::from(tech.grid());
            assert_eq!(found.gaps.get(LAYER), Some(&(ARRAY, past)));
            if past <= i128::from(i64::MAX) {
                gaps_held(&found).unwrap();
            } else {
                assert_eq!(
                    gaps_held(&found),
                    Err(Error::Layout(format!(
                        "the gap a grid step past the arrays' reach on via2: {past} nm, past the 64 bits in which its message holds it"
                    )))
                );
            }
        }
    }
}

#[test]
fn a_realized_cluster_keeps_a_required_gap_past_64_bits() {
    let h = (1i64 << 62) - 1;
    let mut descriptor = request_testing::descriptor("gf180mcuD");
    descriptor
        .layout
        .get_or_insert_default()
        .cuts
        .iter_mut()
        .find(|c| c.name == LAYER)
        .unwrap()
        .array_reach_nm = 2 * h;
    let tech = Tech::new(descriptor).unwrap();
    let mut cloud: Vec<_> = (0..16)
        .map(|_| ("a".into(), Shape::new(LAYER, Rect::new(0, 0, h, h), "a")))
        .collect();
    cloud.push((
        "b".into(),
        Shape::new(LAYER, Rect::new(h, 0, 2 * h, h), "a"),
    ));
    // Sixteen coincident cuts meet the count and both extents; closing
    // their solid union keeps them together. All edges and half the
    // reach are multiples of h, keeping the closing's raster small.
    // a's coincident cuts are crowded (0<360), so the abutting a/b
    // pair needs reach+grid = 2*h+5 = (MAX-1)+5 = MAX+4, in i128.
    let past = 2 * i128::from(h) + i128::from(tech.grid());
    assert_eq!(
        gaps(&tech, &cloud, &[]),
        expected(LAYER, &[("a", "b")], past)
    );
    // Their facing gap is 0<past. The realized-cut check must report
    // the same wide required gap, without narrowing it to 64 bits.
    let text = fault(&tech, &cloud, &[]);
    assert!(
        text.ends_with(&format!("[('{LAYER}', ['a', 'b'], {past})]")),
        "{text}"
    );
}

#[test]
fn a_closing_past_the_rasters_squares_is_refused() {
    // A 4 x 4 array at pitch 520 spans 1820 nm. Closing by half the
    // reach, 7451, adds four halves of margin: 1820+4*7451=31624.
    // The shared grid is gcd(260,520,7451)=1, so 31624^2>10^9 squares
    // must be refused before allocation by every reader and selection.
    let mut descriptor = request_testing::descriptor("gf180mcuD");
    let layout = descriptor.layout.get_or_insert_default();
    for cut in layout.cuts.iter_mut().filter(|c| c.name == LAYER) {
        cut.array_reach_nm = 14_902;
    }
    let tech = Tech::new(descriptor).expect("the rules");
    let cuts = cuts(&grid(0, 0, 4, 4, 260));
    let shapes: Vec<Shape> = cuts.iter().map(|(_, s)| s.clone()).collect();
    let refused = Error::Layout(
        "via2: 16 cuts closed by half the arrays' reach, 7451 nm, on a grid of 1 nm: 31624 by \
         31624 squares, past the 1000000000 that the arrays' rule's raster takes"
            .into(),
    );
    assert_eq!(
        cluster_gaps(&tech, &cuts, &BTreeSet::new()).map(|_| ()),
        Err(refused.clone())
    );
    assert_eq!(check_clusters(&tech, &cuts, &[]), Err(refused.clone()));
    assert_eq!(
        unspaced_arrays(&tech, &shapes, &[]).map(|_| ()),
        Err(refused.clone())
    );
    let routed = [placing::fixed(
        "w",
        &Shape::new(LAYER, Rect::new(10_000, 0, 10_260, 260), "a"),
    )];
    let before: Vec<(Footprint, Shape)> = shapes
        .iter()
        .map(|s| (placing::fixed("existing geometry", s), s.clone()))
        .collect();
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    assert_eq!(
        array_rule(&tech, &mut c, &routed, &before).map(|_| ()),
        Err(refused)
    );
}

#[test]
fn a_reach_below_0_is_refused_where_the_closing_grows_by_it() {
    // With SKY130's zero array count and extent, even one cut reaches
    // closing. Half of reach=-1 floors to -1, an invalid growth; half of
    // reach=1 floors to 0, valid and unable to join cuts 1000 nm apart.
    // The same refusal must reach every reader and old-group selection.
    for (reach, refused) in [
        (
            -1,
            Some(Error::Layout(
                "via2: 1 cuts closed by half the arrays' reach, -1 nm, below 0, by which the \
                 arrays' rule's raster can't grow them"
                    .into(),
            )),
        ),
        (1, None),
    ] {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for cut in layout.cuts.iter_mut().filter(|c| c.name == LAYER) {
            cut.array_reach_nm = reach;
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let shapes: Vec<Shape> = [0, 1200]
            .iter()
            .map(|&x| Shape::new(LAYER, Rect::new(x, 0, x + 200, 200), "a"))
            .collect();
        let cuts: Vec<(String, Shape)> = shapes.iter().map(|s| ("v".into(), s.clone())).collect();
        let routed = [placing::fixed(
            "w",
            &Shape::new(LAYER, Rect::new(10_000, 0, 10_200, 200), "a"),
        )];
        let before: Vec<(Footprint, Shape)> = shapes
            .iter()
            .map(|s| (placing::fixed("existing geometry", s), s.clone()))
            .collect();
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let found = [
            cluster_gaps(&tech, &cuts, &BTreeSet::new()).map(|_| ()),
            check_clusters(&tech, &cuts, &[]),
            unspaced_arrays(&tech, &shapes, &[]).map(|_| ()),
            array_rule(&tech, &mut c, &routed, &before).map(|_| ()),
        ];
        for (call, found) in ["gaps", "check", "decks", "selection"].iter().zip(found) {
            assert_eq!(found.err(), refused.clone(), "{reach} {call}");
        }
    }
}

#[test]
fn a_reach_that_cancels_the_cuts_size_is_refused() {
    // Reach=-260 cancels size=260, leaving zero-width spatial cells:
    // the named zero-cell refusal precedes division in every reader.
    // At -259 and -261 the cell width is nonzero; no cuts join, so no
    // 16-cut component reaches the negative-half closing refusal.
    for (reach, refused) in [
        (
            -260,
            Some(Error::Layout(
                "via2: cuts 260 nm wide with the arrays' reach -260 nm, which leave the cells in \
                 which the arrays' rule finds cuts within the reach 0 nm across"
                    .into(),
            )),
        ),
        (-259, None),
        (-261, None),
    ] {
        let mut descriptor = request_testing::descriptor("gf180mcuD");
        let layout = descriptor.layout.get_or_insert_default();
        for cut in layout.cuts.iter_mut().filter(|c| c.name == LAYER) {
            cut.array_reach_nm = reach;
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let cuts: Vec<(String, Shape)> = cuts(&grid(0, 0, 4, 4, 360))
            .into_iter()
            .map(|(_, s)| ("v".to_string(), s))
            .collect();
        let shapes: Vec<Shape> = cuts.iter().map(|(_, s)| s.clone()).collect();
        let routed = [placing::fixed(
            "w",
            &Shape::new(LAYER, Rect::new(10_000, 0, 10_260, 260), "a"),
        )];
        let before: Vec<(Footprint, Shape)> = shapes
            .iter()
            .map(|s| (placing::fixed("existing geometry", s), s.clone()))
            .collect();
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let found = [
            cluster_gaps(&tech, &cuts, &BTreeSet::new()).map(|_| ()),
            check_clusters(&tech, &cuts, &[]),
            unspaced_arrays(&tech, &shapes, &[]).map(|_| ()),
            array_rule(&tech, &mut c, &routed, &before).map(|_| ()),
        ];
        for (call, found) in ["gaps", "check", "decks", "selection"].iter().zip(found) {
            assert_eq!(found.err(), refused.clone(), "{reach} {call}");
        }
    }
}

#[test]
fn two_cuts_face_each_other_across_their_gaps() {
    let (a, b) = (Rect::new(0, 0, 100, 100), Rect::new(150, 50, 250, 150));
    assert_eq!(cut_gaps(&a, &b), (50, -50));
}

#[test]
fn the_proof_requires_array_space_only_for_a_held_old_cut() {
    let tech = tech();
    for (gap, held, lacking) in [(355, true, true), (360, true, false), (355, false, false)] {
        let mut clusters = Clusters::default();
        clusters.gaps.insert(LAYER.into(), (ARRAY, PAST));
        if held {
            clusters.before.insert(
                ("v".into(), LAYER.into()),
                Before {
                    holders: BTreeSet::from(["arr".into()]),
                    crowded: false,
                },
            );
        }
        let old = placing::fixed("arr", &Shape::new(LAYER, Rect::new(0, 0, SIZE, SIZE), "a"));
        let routed = placing::fixed(
            "v",
            &Shape::new(LAYER, Rect::new(SIZE + gap, 0, 2 * SIZE + gap, SIZE), "a"),
        );
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let at = |f: &Footprint| f.shape(&HashMap::from([("$zero".into(), 0)]));
        let found = proofs::check_separation(
            &tech,
            &mut c,
            &routed,
            &old,
            &at,
            &proofs::Separation {
                clustered: Some(&clusters),
                drawn_before: true,
                ..Default::default()
            },
        )
        .unwrap();
        // Held means gap>=360, so 355 fails and 360 passes. Unheld means
        // ordinary cut space>=260, which 355 satisfies. The refusal names
        // the routed owner and the old holder on their shared cut layer.
        assert_eq!(
            found
                .iter()
                .map(|(lack, _)| (
                    &lack.first[..],
                    &lack.first_layer[..],
                    &lack.second[..],
                    &lack.second_layer[..]
                ))
                .collect::<Vec<_>>(),
            if lacking {
                vec![("v", LAYER, "arr", LAYER)]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn a_geometric_array_order_reaches_the_grid_boundary_before_the_gap_message() {
    use graph_rust_proto::ledare::routing::spatial_order::Direction;
    for old in [false, true] {
        for over in [false, true] {
            // The tight 4 x 4 a spans 1820. A routed b has left offset
            // -130; an old b starts at zero. Thus b.x-a.x >= past+1950
            // or $zero-a.x >= past+1820. The largest representable grid
            // value is floor(MAX/5)*5; one grid step more must be refused.
            let offset = if old { 1820 } else { 1950 };
            let max_grid = (i64::MAX / 5) * 5;
            let past = max_grid - offset + if over { 5 } else { 0 };
            let mut descriptor = request_testing::descriptor("gf180mcuD");
            descriptor
                .layout
                .get_or_insert_default()
                .cuts
                .iter_mut()
                .find(|c| c.name == LAYER)
                .unwrap()
                .array_reach_nm = past - 5;
            let tech = Tech::new(descriptor).unwrap();
            let mut routed = footprints("a", grid(0, 0, 4, 4, SPACE));
            let before = if old {
                earlier("b", vec![(0, 0)])
            } else {
                Vec::new()
            };
            let b = if old {
                vec![before[0].0.clone()]
            } else {
                one("b")
            };
            if !old {
                routed.extend(b.clone());
            }
            let mut extents = Ordered::new();
            extents.insert("a".into(), routed[..16].to_vec());
            extents.insert("b".into(), b);
            let mut spaces = OrderSpaces {
                tech: &tech,
                extents,
                own: Ordered::new(),
                rooms: Ordered::new(),
                widened_by: &Ordered::new(),
                objects: &Ordered::new(),
                default_space: tech.grid(),
                spaced: &spacings::Asked::default(),
                clustered: Clusters::default(),
                gaps: Default::default(),
                wide: Default::default(),
                widths: Default::default(),
            };
            let graph = Graph {
                orders: vec![SpatialOrder {
                    direction: buffa::EnumValue::from(Direction::LEFT_TO_RIGHT),
                    items: vec!["a".into(), "b".into()],
                    layers: vec![LAYER.into()],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let mut c = Constraints::new(tech.grid(), &[], metric::Native);
            let result = selected(&mut c, &graph, &mut spaces, &[], &routed, &[], &before);
            if over {
                let after = if old { "$zero" } else { "b.x" };
                let rounded = i128::from(max_grid) + 5;
                // Selection re-states the graph order with the array gap;
                // its last cut column is the first unrepresentable row.
                let Error::Metric(metric::Error::Refused(text)) = result.unwrap_err() else {
                    panic!("the geometric difference must be the first refusal");
                };
                assert!(text.starts_with("orders[0]: a left of b on via2,"));
                assert!(text.contains("as cuts of an array"));
                assert!(text.ends_with(&format!(
                    ": {after} - a.x >= {rounded} nm, past the 64 bits in which the solve holds a difference"
                )));
            } else {
                let found = result.unwrap();
                assert_eq!(found.gaps.get(LAYER), Some(&(ARRAY, i128::from(past))));
                gaps_held(&found).unwrap(); // past itself is below MAX in all four inputs.
            }
        }
    }
}

#[test]
fn mixed_single_column_and_rectangular_arrays_are_selected_as_blocks() {
    let tech = tech();
    // 3x4 (12 cuts) + 1x4 (4 cuts) = 16 cuts: single-column multi-cut arrays
    // must join multi-via block discovery so the solver enforces past-reach
    // separation instead of tripping the post-solve cluster fault.
    let mut routed = footprints("wide", grid(0, 0, 3, 4, SPACE));
    routed.extend(footprints("slim", grid(0, 0, 1, 4, SPACE)));
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let found = array_rule(&tech, &mut c, &routed, &[]).unwrap();
    assert_eq!(
        found.pairs,
        BTreeSet::from([(LAYER.into(), BTreeSet::from(["slim".into(), "wide".into()]),)])
    );

    // Non-square 3x5 (15 cuts) next to a 1-cut via reaches 16 cuts and
    // array_extent_nm on both axes, so Rule 1 selects it against any via;
    // 3x4 (12 cuts) + 1-cut via stays at most 14 < 16 and is not selected.
    let mut tall = footprints("tall", grid(0, 0, 3, 5, SPACE));
    tall.extend(one("single"));
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let found_tall = array_rule(&tech, &mut c, &tall, &[]).unwrap();
    assert_eq!(
        found_tall.pairs,
        BTreeSet::from([(
            LAYER.into(),
            BTreeSet::from(["single".into(), "tall".into()]),
        )])
    );

    let mut short = footprints("short", grid(0, 0, 3, 4, SPACE));
    short.extend(one("single"));
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let found_short = array_rule(&tech, &mut c, &short, &[]).unwrap();
    assert!(found_short.pairs.is_empty(), "{:?}", found_short.pairs);
}

#[test]
fn mixed_block_component_near_completion_with_single_cut_is_selected() {
    let tech = tech();
    // 3x4 (12 cuts) + 1x3 (3 cuts) = 15 block cuts; adding a reachable 1-cut
    // via completes a 16-cut cluster. Near-completion discovery must hold both
    // the internal block edge and the neighbor edge.
    let mut routed = footprints("wide", grid(0, 0, 3, 4, SPACE));
    routed.extend(footprints("mid", grid(0, 0, 1, 3, SPACE)));
    routed.extend(one("single"));
    // Keep `wide` (right edge +1300) and `single` (grown left edge -390) > 405
    // apart so `mid` (width 260) is the sole bridge between them.
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    c.add("wide.x", "mid.x", 1650, "w-m", &[], "").unwrap();
    c.add("mid.x", "wide.x", -1700, "m-w", &[], "").unwrap();
    c.add("mid.x", "single.x", 700, "m-s", &[], "").unwrap();
    c.add("single.x", "mid.x", -750, "s-m", &[], "").unwrap();
    let found = array_rule(&tech, &mut c, &routed, &[]).unwrap();
    assert_eq!(
        found.pairs,
        BTreeSet::from([
            (LAYER.into(), BTreeSet::from(["mid".into(), "wide".into()])),
            (
                LAYER.into(),
                BTreeSet::from(["mid".into(), "single".into()])
            ),
        ]),
        "3x4 + 1x3 + 1x1 component must hold both internal and neighbor pairs: {:?}",
        found.pairs
    );

    // Without the single-cut neighbor, 3x4 + 1x3 = 15 < 16 is not held.
    let mut blocks_only = footprints("wide", grid(0, 0, 3, 4, SPACE));
    blocks_only.extend(footprints("mid", grid(0, 0, 1, 3, SPACE)));
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let found_only = array_rule(&tech, &mut c, &blocks_only, &[]).unwrap();
    assert!(
        found_only.pairs.is_empty(),
        "15 cuts with no neighbor must not be held: {:?}",
        found_only.pairs
    );
}

#[test]
fn single_cut_bridging_two_blocks_is_selected_when_within_bridge_reach() {
    let tech = tech();
    // Positive: 3x4 (12) — 1x1 (bridge) — 1x3 (3) where `wide` and `mid` are
    // separated past `reach` (405) so `bridge` is the sole link between them,
    // yet within `2 * reach + span(bridge)` so `bridge` can touch both.
    let mut routed = footprints("wide", grid(0, 0, 3, 4, SPACE));
    routed.extend(one("bridge"));
    routed.extend(footprints("mid", grid(0, 0, 1, 3, SPACE)));
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    // wide right edge = 1300; bridge grown box = [bridge.x - 390, bridge.x + 390];
    // place bridge.x = 1890 (left grown 1500, gap 200 <= 400; right grown 2280)
    // and mid.x = 2420 (gap from wide = 1120 > 405, gap from bridge right = 140 <= 400).
    hold(&mut c, "wide", 0);
    hold(&mut c, "bridge", 1890);
    hold(&mut c, "mid", 2420);
    let found = array_rule(&tech, &mut c, &routed, &[]).unwrap();
    assert_eq!(
        found.pairs,
        BTreeSet::from([
            (
                LAYER.into(),
                BTreeSet::from(["bridge".into(), "wide".into()])
            ),
            (
                LAYER.into(),
                BTreeSet::from(["bridge".into(), "mid".into()])
            ),
        ]),
        "single cut bridging 3x4 and 1x3 must hold both bridge pairs: {:?}",
        found.pairs
    );

    // Negative: `wide` and `mid` proven past `2 * reach + span(bridge) + grid`
    // (2*400 + 780 + 5 = 1585) with an unconstrained `bridge` must NOT be
    // bridged into a false cluster.
    let mut c_far = Constraints::new(tech.grid(), &[], metric::Native);
    hold(&mut c_far, "wide", 0);
    hold(&mut c_far, "mid", 3000);
    let found_far = array_rule(&tech, &mut c_far, &routed, &[]).unwrap();
    assert!(
        found_far.pairs.is_empty(),
        "distant blocks must not be falsely bridged by a floating single cut: {:?}",
        found_far.pairs
    );
}
