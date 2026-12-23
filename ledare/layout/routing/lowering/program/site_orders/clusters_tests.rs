// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for cross-orbit cut-array cluster witness handling
//! (`cross_clusters`).

use super::*;
use crate::site_orders::tests::pad;
use buffa::MessageField;
use pdk_rust_proto::ledare::{Cut, Layer, LayoutRules, Pdk};

fn synthetic_arrayed_cut_tech() -> Tech {
    let pdk = Pdk {
        name: "synthetic".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![
                Layer {
                    name: "m2".into(),
                    min_width_nm: 280,
                    min_space_nm: 280,
                    ..Default::default()
                },
                Layer {
                    name: "m3".into(),
                    min_width_nm: 280,
                    min_space_nm: 280,
                    ..Default::default()
                },
            ],
            metals: vec!["m2".into(), "m3".into()],
            cuts: vec![Cut {
                name: "via2".into(),
                below: vec!["m2".into()],
                above: "m3".into(),
                size_nm: 260,
                space_nm: 260,
                array_space_nm: 405,
                array_cuts: 4,
                array_reach_nm: 540,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    Tech::new(pdk).expect("synthetic arrayed cut tech")
}

fn cuts_2x2(owner: &str, vx: &str, vy: &str) -> Vec<Footprint> {
    // 2x2 array of 260 nm cuts spaced 260 nm apart: centers at ±260 nm,
    // cut bbox spans [-390, +390] (780x780 nm).
    let mut out = Vec::with_capacity(4);
    for dx in [-260i128, 260] {
        for dy in [-260i128, 260] {
            out.push(Footprint {
                owner: owner.into(),
                layer: "via2".into(),
                net: "n".into(),
                x0: Expr::new(vx, dx - 130),
                y0: Expr::new(vy, dy - 130),
                x1: Expr::new(vx, dx + 130),
                y1: Expr::new(vy, dy + 130),
                joins: BTreeSet::new(),
                of: Vec::new(),
            });
        }
    }
    out
}

/// `cols` by `rows` cuts of 260 nm, 260 nm apart, from the corner `vx`, `vy`.
fn grid_cuts(owner: &str, vx: &str, vy: &str, cols: i128, rows: i128) -> Vec<Footprint> {
    let mut out = Vec::new();
    for c in 0..cols {
        for r in 0..rows {
            let x = c * 520;
            let y = r * 520;
            out.push(Footprint {
                owner: owner.into(),
                layer: "via2".into(),
                net: "n".into(),
                x0: Expr::new(vx, x),
                y0: Expr::new(vy, y),
                x1: Expr::new(vx, x + 260),
                y1: Expr::new(vy, y + 260),
                joins: BTreeSet::from([owner.into()]),
                of: Vec::new(),
            });
        }
    }
    out
}

fn minimal_local(
    orbit: usize,
    guard: &str,
    site: &str,
    alt: &str,
    via_name: &str,
    footprints: Vec<Footprint>,
) -> Local<metric::Native> {
    Local {
        orbit,
        guard: guard.into(),
        choice: vec![(site.into(), alt.into())],
        dead: None,
        private: BTreeSet::from([via_name.into()]),
        own_nodes: Ordered::new(),
        probe: None,
        variables: BTreeSet::new(),
        edges: Vec::new(),
        sums: Vec::new(),
        objective: Ordered::new(),
        extent: Ordered::new(),
        cell_box: Ordered::new(),
        ties: Vec::new(),
        footprints,
        rooms: Vec::new(),
        order_shapes: Vec::new(),
        run_ends: Ordered::new(),
        choices: Vec::new(),
        coupled: Vec::new(),
        dropped_base_choices: BTreeSet::new(),
        dropped_base_cuts: Ordered::new(),
        partial_base_option_rows: Ordered::new(),
        partial_base_option_dropped: Ordered::new(),
        changed_base_vias: BTreeSet::new(),
        changed_base_cuts: Ordered::new(),
        priv_edges: Vec::new(),
        priv_vias: Vec::new(),
        own_segments: Vec::new(),
        own_alias: Ordered::new(),
        base_joined_layers: Ordered::new(),
        changed_order_extents: Ordered::new(),
        changed_order_own: Ordered::new(),
        changed_order_rooms: Ordered::new(),
        changed_order_widened: Ordered::new(),
        targets: Ordered::new(),
        stated: BTreeSet::new(),
        option_rows: Default::default(),
        guarded_joint: Vec::new(),
        guarded_barred: Vec::new(),
        edge_vars: Ordered::new(),
        pads: None,
        read_bounds: None,
        clusters: Clusters::default(),
        offered: Vec::new(),
        near: Vec::new(),
        widths: None,
        slot_extents: Ordered::new(),
        slot_own: Ordered::new(),
        slot_rooms: Ordered::new(),
        slot_widened: Ordered::new(),
        default_space: None,
        widths_used: BTreeSet::new(),
        base_orders: Vec::new(),
    }
}

#[test]
fn cross_clusters_drops_unenforced_empty_witness_so_bridge_survives() {
    // Four base 2x2 blocks (16 cuts total) within `past = 545 nm` in the
    // difference graph, while `base_clusters` is empty (simulating a
    // tighter base proof that excluded the base-only component). Two
    // independent site alternatives `s1` and `s2` each add a 2x2 block
    // within 300 nm of `b1`/`b2`. The unenforced empty witness `∅` for
    // `(b1, b2)` must NOT be recorded or subsume the non-empty bridge
    // witness: `(b1, b2)` must still be enforced and projected when both
    // sites are active.
    let tech = synthetic_arrayed_cut_tech();
    let mut constraints = Constraints::new(
        5,
        &[
            ("b1.x", 0),
            ("b1.y", 0),
            ("b2.x", 0),
            ("b2.y", 1080),
            ("b3.x", 0),
            ("b3.y", 2160),
            ("b4.x", 0),
            ("b4.y", 3240),
            ("p1.x", -1080),
            ("p1.y", 0),
            ("p2.x", 1080),
            ("p2.y", 0),
        ],
        metric::Native,
    );
    let mut uncond_probe = constraints.copy_of_differences();
    let mut base_footprints = Vec::new();
    for (name, vx, vy) in [
        ("b1", "b1.x", "b1.y"),
        ("b2", "b2.x", "b2.y"),
        ("b3", "b3.x", "b3.y"),
        ("b4", "b4.x", "b4.y"),
    ] {
        base_footprints.extend(cuts_2x2(name, vx, vy));
    }
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s1",
            "add",
            "p1",
            cuts_2x2("p1", "p1.x", "p1.y"),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s2",
            "add",
            "p2",
            cuts_2x2("p2", "p2.x", "p2.y"),
        ),
    ];
    let live = vec![0usize, 1usize];
    let mut probes = vec![
        constraints.copy_of_differences(),
        constraints.copy_of_differences(),
    ];
    let probe_of = HashMap::from([(0usize, 0usize), (1usize, 1usize)]);
    let mut ordering = Ordering::default();
    let cross_cl = cross_clusters(
        &Among {
            tech: &tech,
            rows_at: &Ordered::new(),
            base_footprints: &base_footprints,
            base_before: &[],
            base_clusters: &Clusters::default(),
            locals: &locals,
            live: &live,
            all_choices: &[],
        },
        &mut constraints,
        &mut Probes {
            uncond: &mut uncond_probe,
            each: &mut probes,
            probe_of: &probe_of,
        },
        &mut ordering,
    )
    .expect("cross_clusters");
    let mut proj_both = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut proj_both);
    let b12 = (
        "via2".to_string(),
        BTreeSet::from(["b1".to_string(), "b2".to_string()]),
    );
    assert!(
        proj_both.pairs.contains(&b12),
        "unenforced empty witness must not erase non-empty witness for (b1, b2): {:?}",
        proj_both.pairs
    );
    let mut proj_none = Clusters::default();
    cross_cl.project(&HashSet::new(), &mut proj_none);
    assert!(
        !proj_none.pairs.contains(&b12),
        "with no active site alternatives, empty base_clusters must remain empty"
    );
    assert!(
        constraints
            .sums()
            .iter()
            .any(|r| r.reason.contains("b1 and b2 on via2")),
        "cross_clusters must emit a guarded array-spacing constraint for (b1, b2): {:?}",
        constraints.sums()
    );
}

#[test]
fn cross_clusters_selects_single_column_and_rectangular_arrays_across_orbits() {
    // Orbit 0 owns a 3x4 (12-cut) via and orbit 1 owns a 1x4 (4-cut) via
    // within reach on an arrayed cut layer (n = 4, n*n = 16). Because
    // `is_block` admits single-column multi-cut arrays, `cross_clusters` must
    // select and guard their pair across orbits.
    let tech = synthetic_arrayed_cut_tech();
    let mut constraints =
        Constraints::new(5, &[("w.x", 0), ("w.y", 0), ("s.y", 0)], metric::Native);
    // `s.x` can move freely in [1580, 2100] (gap from `w`'s right edge 1300 is
    // 280..800 nm, crossing reach = 540 nm).
    constraints
        .add("$zero", "s.x", 1580, "min", &[], "")
        .unwrap();
    constraints
        .add("s.x", "$zero", -2100, "max", &[], "")
        .unwrap();
    let mut uncond_probe = constraints.copy_of_differences();
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s0",
            "wide",
            "w",
            grid_cuts("w", "w.x", "w.y", 3, 4),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s1",
            "slim",
            "s",
            grid_cuts("s", "s.x", "s.y", 1, 4),
        ),
    ];
    let live = vec![0usize, 1usize];
    let mut probes = vec![
        constraints.copy_of_differences(),
        constraints.copy_of_differences(),
    ];
    let probe_of = HashMap::from([(0usize, 0usize), (1usize, 1usize)]);
    let mut ordering = Ordering::default();
    let cross_cl = cross_clusters(
        &Among {
            tech: &tech,
            rows_at: &Ordered::new(),
            base_footprints: &[],
            base_before: &[],
            base_clusters: &Clusters::default(),
            locals: &locals,
            live: &live,
            all_choices: &[],
        },
        &mut constraints,
        &mut Probes {
            uncond: &mut uncond_probe,
            each: &mut probes,
            probe_of: &probe_of,
        },
        &mut ordering,
    )
    .expect("cross_clusters");
    let mut projected = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut projected);
    let pair = (
        "via2".to_string(),
        BTreeSet::from(["s".to_string(), "w".to_string()]),
    );
    assert!(
        projected.pairs.contains(&pair),
        "3x4 + 1x4 across orbits must project into clusters.pairs: {:?}",
        projected.pairs
    );
    assert!(
        cross_cl.held.pairs.contains(&pair),
        "cross_clusters must record distinct-orbit (w, s) in held.pairs for cross_held: {:?}",
        cross_cl.held.pairs
    );
}

#[test]
fn cross_clusters_selects_mixed_block_component_near_completion_with_single_cut() {
    // Orbit 0 owns a 3x4 (12-cut) block, orbit 1 owns a 1x3 (3-cut) block
    // within reach of orbit 0, and base owns a 1x1 (1-cut) via within reach of
    // orbit 1 (total 16 cuts). Near-completion discovery in `cross_clusters`
    // must select and project both `(w, m)` and `(m, s)`.
    let tech = synthetic_arrayed_cut_tech();
    let mut constraints = Constraints::new(
        5,
        &[("w.x", 0), ("w.y", 0), ("m.y", 0), ("s.y", 0)],
        metric::Native,
    );
    // `w` right edge is 1300; `m.x` in [1600, 2000] (gap 300..700); `s.x` in
    // [2160, 2600] (gap from `m` right edge `m.x+260` can be <= 300).
    constraints
        .add("$zero", "m.x", 1600, "m min", &[], "")
        .unwrap();
    constraints
        .add("m.x", "$zero", -2000, "m max", &[], "")
        .unwrap();
    constraints
        .add("$zero", "s.x", 2160, "s min", &[], "")
        .unwrap();
    constraints
        .add("s.x", "$zero", -2600, "s max", &[], "")
        .unwrap();
    let mut uncond_probe = constraints.copy_of_differences();
    let base_footprints = grid_cuts("s", "s.x", "s.y", 1, 1);
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s0",
            "wide",
            "w",
            grid_cuts("w", "w.x", "w.y", 3, 4),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s1",
            "mid",
            "m",
            grid_cuts("m", "m.x", "m.y", 1, 3),
        ),
    ];
    let live = vec![0usize, 1usize];
    let mut probes = vec![
        constraints.copy_of_differences(),
        constraints.copy_of_differences(),
    ];
    let probe_of = HashMap::from([(0usize, 0usize), (1usize, 1usize)]);
    let mut ordering = Ordering::default();
    let cross_cl = cross_clusters(
        &Among {
            tech: &tech,
            rows_at: &Ordered::new(),
            base_footprints: &base_footprints,
            base_before: &[],
            base_clusters: &Clusters::default(),
            locals: &locals,
            live: &live,
            all_choices: &[],
        },
        &mut constraints,
        &mut Probes {
            uncond: &mut uncond_probe,
            each: &mut probes,
            probe_of: &probe_of,
        },
        &mut ordering,
    )
    .expect("cross_clusters");
    let mut projected = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut projected);
    let wm = (
        "via2".to_string(),
        BTreeSet::from(["m".to_string(), "w".to_string()]),
    );
    let ms = (
        "via2".to_string(),
        BTreeSet::from(["m".to_string(), "s".to_string()]),
    );
    assert!(
        projected.pairs.contains(&wm) && projected.pairs.contains(&ms),
        "3x4 + 1x3 + 1x1 across orbits must project both (w, m) and (m, s): {:?}",
        projected.pairs
    );
}

#[test]
fn cross_clusters_selects_single_cut_bridging_two_orbit_blocks() {
    // Orbit 0 owns a 3x4 (12-cut) block `w`, orbit 1 owns a 1x3 (3-cut) block
    // `m` separated past `reach` from `w`, and base owns a 1x1 via `b` between
    // them within reach of both (3x4 + 1x1 + 1x3 = 16 cuts). `cross_clusters`
    // must discover the single-cut bridge and project both `(w, b)` and `(m, b)`.
    let tech = synthetic_arrayed_cut_tech();
    // `w` right edge is 1300; `b` sits at x=1700 (cut [1700, 1960], grown
    // [1440, 2220], within 400 of `w`); `m` sits at x=2360 (gap from `w` =
    // 1060 > 405, gap from `b` = 400 <= reach, within bridge_space = 1585).
    let mut constraints = Constraints::new(
        5,
        &[
            ("w.x", 0),
            ("w.y", 0),
            ("b.x", 1700),
            ("b.y", 0),
            ("m.x", 2360),
            ("m.y", 0),
        ],
        metric::Native,
    );
    let mut uncond_probe = constraints.copy_of_differences();
    let base_footprints = grid_cuts("b", "b.x", "b.y", 1, 1);
    let locals = vec![
        minimal_local(
            0,
            "$alt.0",
            "s0",
            "wide",
            "w",
            grid_cuts("w", "w.x", "w.y", 3, 4),
        ),
        minimal_local(
            1,
            "$alt.1",
            "s1",
            "mid",
            "m",
            grid_cuts("m", "m.x", "m.y", 1, 3),
        ),
    ];
    let live = vec![0usize, 1usize];
    let mut probes = vec![
        constraints.copy_of_differences(),
        constraints.copy_of_differences(),
    ];
    let probe_of = HashMap::from([(0usize, 0usize), (1usize, 1usize)]);
    let mut ordering = Ordering::default();
    let cross_cl = cross_clusters(
        &Among {
            tech: &tech,
            rows_at: &Ordered::new(),
            base_footprints: &base_footprints,
            base_before: &[],
            base_clusters: &Clusters::default(),
            locals: &locals,
            live: &live,
            all_choices: &[],
        },
        &mut constraints,
        &mut Probes {
            uncond: &mut uncond_probe,
            each: &mut probes,
            probe_of: &probe_of,
        },
        &mut ordering,
    )
    .expect("cross_clusters");
    let mut projected = Clusters::default();
    cross_cl.project(&HashSet::from([0usize, 1usize]), &mut projected);
    let wb = (
        "via2".to_string(),
        BTreeSet::from(["b".to_string(), "w".to_string()]),
    );
    let mb = (
        "via2".to_string(),
        BTreeSet::from(["b".to_string(), "m".to_string()]),
    );
    assert!(
        projected.pairs.contains(&wb) && projected.pairs.contains(&mb),
        "single-cut bridge between orbit blocks must project both (w, b) and (m, b): {:?}",
        projected.pairs
    );
}

/// `cross_clusters` among `base_footprints` and `locals`, all live, where a
/// block of 3 by 4 cuts, `w`, one of 1 by 3, `m`, and two single cuts, `s` and
/// `u`, are pinned, `m` nearer each of the others than the array's space: `w`
/// and `m` have 15 cuts, which make no array of 16, but with `s` or `u`.
fn cross_clusters_of_pinned_blocks(
    base_footprints: &[Footprint],
    locals: &[Local<metric::Native>],
) -> (
    Result<CrossClusters, Error>,
    Constraints<metric::Native>,
    Ordering,
) {
    // `w` stands at x in [0, 1300] and y in [0, 1820], `m` 300 nm right of it
    // up to y = 1300, `s` 300 nm above `m`, as near `w`, and `u` 300 nm right
    // of `m`, out of the reach of `w`.
    let mut constraints = Constraints::new(
        5,
        &[
            ("w.x", 0),
            ("w.y", 0),
            ("m.x", 1600),
            ("m.y", 0),
            ("s.x", 1600),
            ("s.y", 1600),
            ("u.x", 2160),
            ("u.y", 0),
        ],
        metric::Native,
    );
    let live: Vec<usize> = (0..locals.len()).collect();
    let mut uncond = constraints.copy_of_differences();
    let mut each: Vec<_> = live
        .iter()
        .map(|_| constraints.copy_of_differences())
        .collect();
    let probe_of = live.iter().map(|&n| (n, n)).collect();
    let mut ordering = Ordering::default();
    let found = cross_clusters(
        &Among {
            tech: &synthetic_arrayed_cut_tech(),
            rows_at: &Ordered::new(),
            base_footprints,
            base_before: &[],
            base_clusters: &Clusters::default(),
            locals,
            live: &live,
            all_choices: &[],
        },
        &mut constraints,
        &mut Probes {
            uncond: &mut uncond,
            each: &mut each,
            probe_of: &probe_of,
        },
        &mut ordering,
    );
    (found, constraints, ordering)
}

/// The pairs of vias that `found` holds apart where `taken` are.
fn pairs_where(found: &CrossClusters, taken: &[usize]) -> Vec<Vec<String>> {
    let mut projected = Clusters::default();
    found.project(&taken.iter().copied().collect(), &mut projected);
    projected
        .pairs
        .into_iter()
        .map(|(_, pair)| pair.into_iter().collect())
        .collect()
}

#[test]
fn cross_clusters_holds_a_near_complete_cluster_only_where_its_neighbour_is_drawn() {
    // `m` is one site's alternative, and `s` one of another's, whose siblings
    // are `t`, which draws nothing here, and `u`: `m` is refused with `s` and
    // with `u`, and is not with `t`.
    let locals = [
        minimal_local(
            0,
            "$alt.m",
            "s0",
            "mid",
            "m",
            grid_cuts("m", "m.x", "m.y", 1, 3),
        ),
        minimal_local(
            1,
            "$alt.s",
            "s1",
            "single",
            "s",
            grid_cuts("s", "s.x", "s.y", 1, 1),
        ),
        minimal_local(1, "$alt.t", "s1", "none", "t", Vec::new()),
        minimal_local(
            1,
            "$alt.u",
            "s1",
            "further",
            "u",
            grid_cuts("u", "u.x", "u.y", 1, 1),
        ),
    ];
    let base = grid_cuts("w", "w.x", "w.y", 3, 4);
    let (found, constraints, ordering) = cross_clusters_of_pinned_blocks(&base, &locals);
    let found = found.expect("cross_clusters");
    assert_eq!(pairs_where(&found, &[0, 2]), Vec::<Vec<String>>::new());
    assert_eq!(
        pairs_where(&found, &[0, 1]),
        [["m", "s"], ["m", "w"], ["s", "w"]]
    );
    assert_eq!(pairs_where(&found, &[0, 3]), [["m", "u"], ["m", "w"]]);
    // The rows that keep a binary at 0 keep that of two alternatives there.
    let both = |other: &str| {
        let key = ("$alt.m".to_string(), other.to_string());
        ordering.boths.get(&key).expect("a binary of both").clone()
    };
    let refused: BTreeSet<_> = constraints
        .sums()
        .iter()
        .filter(|r| r.terms.len() == 1 && r.upper == Some(0))
        .map(|r| r.terms[0].0.clone())
        .collect();
    assert_eq!(refused, BTreeSet::from([both("$alt.s"), both("$alt.u")]));
}

#[test]
fn cross_clusters_refuses_no_always_drawn_cluster_that_an_alternative_completes() {
    // `w` has its 12 cuts in every alternative of its site, and `m` is the
    // base's, so the 15 cuts are drawn whatever is taken. Only `s` completes
    // them, and its sibling `t` leaves a layout to draw.
    let mut wide = minimal_local(0, "$alt.w", "s0", "wide", "own", Vec::new());
    wide.changed_base_cuts
        .insert("w".into(), grid_cuts("w", "w.x", "w.y", 3, 4));
    let locals = [
        wide,
        minimal_local(
            1,
            "$alt.s",
            "s1",
            "single",
            "s",
            grid_cuts("s", "s.x", "s.y", 1, 1),
        ),
        minimal_local(1, "$alt.t", "s1", "none", "t", Vec::new()),
    ];
    let mut base = grid_cuts("w", "w.x", "w.y", 1, 1);
    base.extend(grid_cuts("m", "m.x", "m.y", 1, 3));
    let (found, _, _) = cross_clusters_of_pinned_blocks(&base, &locals);
    let found = found.expect("a layout with `t`");
    assert_eq!(pairs_where(&found, &[0, 2]), Vec::<Vec<String>>::new());
    assert_eq!(
        pairs_where(&found, &[0, 1]),
        [["m", "s"], ["m", "w"], ["s", "w"]]
    );
}

#[test]
fn cross_clusters_holds_a_base_via_whose_cuts_an_alternative_leaves_as_they_are() {
    // One site's alternative changes a pad of the base's `w` and leaves its 12
    // cuts, or adds the last 4 of them, and draws `s`; another's draws `m`. The
    // three make an array with both taken. `cross_held` doesn't see all of
    // `w`'s cuts, as the base has some too, so (`w`, `m`) is held here, with
    // `$alt.w` and `$alt.m` together, whichever site comes first.
    for (in_base, m_first) in [(3, false), (2, false), (3, true), (2, true)] {
        let mut wide = minimal_local(
            0,
            "$alt.w",
            "s0",
            "wide",
            "s",
            grid_cuts("s", "s.x", "s.y", 1, 1),
        );
        let cuts = grid_cuts("w", "w.x", "w.y", 3, 4);
        let base = grid_cuts("w", "w.x", "w.y", in_base, 4);
        let added = cuts[base.len()..].iter().cloned();
        wide.footprints.extend(added);
        wide.changed_base_cuts.insert("w".into(), cuts);
        let mut locals = [
            wide,
            minimal_local(0, "$alt.n", "s0", "none", "t", Vec::new()),
            minimal_local(
                1,
                "$alt.m",
                "s1",
                "mid",
                "m",
                grid_cuts("m", "m.x", "m.y", 1, 3),
            ),
        ];
        if m_first {
            locals.reverse();
        }
        let (found, constraints, ordering) = cross_clusters_of_pinned_blocks(&base, &locals);
        let found = found.expect("cross_clusters");
        assert_eq!(
            pairs_where(&found, &[0, 2]),
            [["m", "s"], ["m", "w"], ["s", "w"]]
        );
        let handed: Vec<_> = found.held.pairs.iter().map(|(_, pair)| pair).collect();
        assert_eq!(
            handed,
            [&BTreeSet::from(["m".to_string(), "s".to_string()])]
        );
        let both = ordering
            .boths
            .get(&("$alt.m".to_string(), "$alt.w".to_string()))
            .expect("a binary of both");
        assert!(
            constraints.sums().iter().any(|r| {
                r.terms == [(both.clone(), 1)]
                    && r.upper == Some(0)
                    && ["w and m on via2", "m and w on via2"]
                        .iter()
                        .any(|pair| r.reason.starts_with(pair))
            }),
            "no row holds `w` and `m` apart: {:?}",
            constraints.sums()
        );
    }
}

#[test]
fn separate_bbox_guarded_never_emits_order_for_unheld_existing_geometry() {
    let mut c = Constraints::new(5, &[], metric::Native);
    let via_fp = pad("v1", "via3", "vref", "v1.x", "v1.y", 100, 100);
    let unheld_fp = pad(UNHELD, "via3", "obs", "$zero", "$zero", 100, 100);
    let named_fp = pad("obj0", "via3", "obs", "$zero", "$zero", 100, 100);
    let open_box: Boxed = [(None, None); 4];
    let fixed_box: Boxed = [
        (Some(-100), Some(-100)),
        (Some(-100), Some(-100)),
        (Some(100), Some(100)),
        (Some(100), Some(100)),
    ];

    let mut out_unheld = Ordering::default();
    separate_bbox_guarded(
        &mut c,
        &via_fp,
        &open_box,
        &unheld_fp,
        &fixed_box,
        405,
        None,
        &[],
        &["v1".into(), UNHELD.into()],
        &mut out_unheld,
    )
    .expect("separate against unheld");
    // Separation rows are enforced (4 sides + 1 one-hot), but no `SpatialOrder`
    // naming `"existing geometry"` is emitted into `out.taken`.
    assert_eq!(c.sums().len(), 5);
    assert!(out_unheld.taken.is_empty());

    let mut out_named = Ordering::default();
    separate_bbox_guarded(
        &mut c,
        &via_fp,
        &open_box,
        &named_fp,
        &fixed_box,
        405,
        None,
        &[],
        &["v1".into(), "obj0".into()],
        &mut out_named,
    )
    .expect("separate against named object");
    assert_eq!(out_named.taken.len(), 4);
    assert!(
        out_named
            .taken
            .iter()
            .all(|t| t.order.items.contains(&"obj0".to_string()))
    );
}
