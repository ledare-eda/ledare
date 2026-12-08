// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rules over hand-built summaries, each place a word that names it.

use super::*;

/// A place, as a test names it.
type At = &'static str;

fn items(names: &[(&str, At)]) -> Vec<Item<At>> {
    names
        .iter()
        .map(|&(name, at)| Item::new(name, at))
        .collect()
}

/// A layout written at `at` that draws `devices`, places `instances` and
/// calls `calls`, each a subcell's name, its row and its turn.
fn drawing(
    at: At,
    devices: &[(&str, At)],
    instances: &[(&str, At)],
    calls: &[(&str, At, i64)],
) -> Drawing<At> {
    Drawing {
        at,
        devices: items(devices),
        units: Vec::new(),
        instances: items(instances),
        calls: calls
            .iter()
            .map(|&(subcell, at, turn)| Call {
                subcell: subcell.to_string(),
                at,
                turn,
            })
            .collect(),
    }
}

/// The subcell `name`, drawing `drawing`, with an axis, and no ports, pins
/// or statements.
fn cut(name: &str, drawing: Drawing<At>) -> Cut<At> {
    Cut {
        name: name.to_string(),
        drawing,
        ports: Vec::new(),
        pins: Vec::new(),
        pass_throughs: Vec::new(),
        axis: true,
        left_to_right_devices: BTreeSet::new(),
        top_to_bottom_devices: BTreeSet::new(),
        statements: Vec::new(),
    }
}

fn with_l2r(mut cut: Cut<At>, devices: &[&str]) -> Cut<At> {
    cut.left_to_right_devices = devices.iter().map(|d| d.to_string()).collect();
    cut
}

/// A block with subcells, whose own layout is `block`, with `subcells`, and
/// whose circuit's devices are those that the layouts draw and place, each
/// a MOSFET, with no pairs.
fn tree(block: Drawing<At>, subcells: Vec<Cut<At>>) -> Tree<At> {
    let devices = std::iter::once(&block)
        .chain(subcells.iter().map(|s| &s.drawing))
        .flat_map(|d| d.devices.iter().chain(&d.instances))
        .map(|item| (item.name.clone(), "a MOSFET".to_string()))
        .collect();
    Tree {
        has_subcells: true,
        devices,
        capacitors: BTreeMap::new(),
        pairs: Vec::new(),
        block,
        subcells,
    }
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_string(), b.to_string())
}

fn refusals(tree: &Tree<At>) -> Vec<(At, String)> {
    tree.check()
        .into_iter()
        .map(|refusal| (refusal.at, refusal.message))
        .collect()
}

fn places(tree: &Tree<At>) -> Vec<At> {
    tree.check().into_iter().map(|refusal| refusal.at).collect()
}

// ---- The call tree, whatever the variant ----

/// The block calls `whole`, which calls `half`; `spare` is called by none.
fn nested() -> Calls<At> {
    Calls {
        block: items(&[("whole", "call whole")]),
        subcells: vec![
            Defined {
                name: "half".to_string(),
                calls: Vec::new(),
            },
            Defined {
                name: "whole".to_string(),
                calls: items(&[("half", "call half")]),
            },
            Defined {
                name: "spare".to_string(),
                calls: Vec::new(),
            },
        ],
    }
}

#[test]
fn a_subcells_level_is_its_depth_in_the_call_tree_at_its_call() {
    assert_eq!(
        nested().levels(),
        BTreeMap::from([
            ("half".to_string(), (2, "call half")),
            ("whole".to_string(), (1, "call whole")),
        ])
    );
}

#[test]
fn a_call_beyond_the_blocks_depth_is_refused_at_it_in_the_order_of_places() {
    // `a` at level 1, `b` at 2 and `c` at 3, whose call stands first.
    let calls = Calls {
        block: items(&[("a", "3 a")]),
        subcells: vec![
            Defined {
                name: "a".to_string(),
                calls: items(&[("b", "2 b")]),
            },
            Defined {
                name: "b".to_string(),
                calls: items(&[("c", "1 c")]),
            },
            Defined {
                name: "c".to_string(),
                calls: Vec::new(),
            },
        ],
    };
    let beyond = |depth: usize| -> Vec<(At, String)> {
        calls
            .beyond(depth)
            .into_iter()
            .map(|r| (r.at, r.message))
            .collect()
    };
    assert_eq!(
        beyond(1),
        [
            (
                "1 c",
                "`c()` is called from the subcell `b`, at level 3 of the block's subcells, but \
                 the block's `subcell_depth` is 1, the levels that its build draws: nesting 3 \
                 levels deep needs `subcell_depth = 3` on the block (`ledare_block`)"
                    .to_string()
            ),
            (
                "2 b",
                "`b()` is called from the subcell `a`, at level 2 of the block's subcells, but \
                 the block's `subcell_depth` is 1, the levels that its build draws: nesting 3 \
                 levels deep needs `subcell_depth = 3` on the block (`ledare_block`)"
                    .to_string()
            ),
        ]
    );
    assert_eq!(beyond(2).len(), 1);
    assert!(beyond(3).is_empty());
}

// ---- The call tree in one variant ----

#[test]
fn a_tree_that_keeps_every_rule_passes() {
    let mut tree = tree(
        drawing("layout", &[("M3", "row M3")], &[], &[("s", "row s", 180)]),
        vec![with_l2r(
            cut(
                "s",
                drawing("def s", &[("M1", "row M"), ("M2", "row M")], &[], &[]),
            ),
            &["M1", "M2"],
        )],
    );
    tree.pairs = vec![pair("M1", "M2")];
    assert_eq!(refusals(&tree), []);
}

#[test]
fn a_device_that_two_layouts_draw_is_refused_at_the_seconds_row() {
    let tree = tree(
        drawing(
            "layout",
            &[("M1", "block's row")],
            &[("X1", "block's cells")],
            &[],
        ),
        vec![cut(
            "s",
            drawing(
                "def s",
                // A layout's own rows that draw one twice are the rows'
                // placement's to refuse.
                &[
                    ("M1", "s's row"),
                    ("M2", "s's row"),
                    ("M2", "s's other row"),
                ],
                &[("X1", "s's cells")],
                &[],
            ),
        )],
    );
    assert_eq!(
        refusals(&tree),
        [
            (
                "s's row",
                "\"M1\" is drawn by the block's own layout too: the block's layout and its \
                 subcells draw each device and place each instance once between them, and the \
                 subcell `s` draws it here"
                    .to_string()
            ),
            (
                "s's cells",
                "\"X1\" is drawn by the block's own layout too: the block's layout and its \
                 subcells draw each device and place each instance once between them, and the \
                 subcell `s` places it here"
                    .to_string()
            ),
        ]
    );
}

#[test]
fn a_device_that_no_layout_draws_is_refused_at_the_blocks_layout_where_it_has_subcells() {
    let mut tree = tree(drawing("layout", &[("M1", "row")], &[], &[]), Vec::new());
    tree.devices
        .insert("M2".to_string(), "a MOSFET".to_string());
    assert_eq!(
        refusals(&tree),
        [(
            "layout",
            "\"M2\" is drawn by no diagram: a diagram with subcells draws each device and places \
             each instance of its block's circuit exactly once, in the block's own layout or in a \
             subcell that it calls"
                .to_string()
        )]
    );
    // Without subcells, `Layout.finish` counts them.
    tree.has_subcells = false;
    assert_eq!(refusals(&tree), []);
}

#[test]
fn a_pair_split_between_two_layouts_is_refused_at_the_later_ones_row() {
    let mut tree = tree(
        drawing("layout", &[("M2", "block's row")], &[], &[]),
        vec![cut("s", drawing("def s", &[("M1", "s's row")], &[], &[]))],
    );
    tree.pairs = vec![pair("M1", "M2")];
    assert_eq!(
        refusals(&tree),
        [(
            "s's row",
            "the pair \"M1\" and \"M2\" is split between the block's own layout and the subcell \
             `s`: a pair stands in one diagram, about its axis, as no statement holds a point of \
             one solve against one of another"
                .to_string()
        )]
    );
}

#[test]
fn a_pair_of_instances_split_between_two_layouts_is_refused_at_the_later_ones_row() {
    // X1 placed by the block's own layout and its image X2 by a subcell,
    // neither drawn in rows of capacitor units: refused as split, as a
    // pair of devices is, not counted as a pair in tiles.
    let mut tree = tree(
        drawing("layout", &[], &[("X1", "block's row")], &[]),
        vec![cut("s", drawing("def s", &[], &[("X2", "s's row")], &[]))],
    );
    tree.pairs = vec![pair("X1", "X2")];
    assert_eq!(
        refusals(&tree),
        [(
            "s's row",
            "the pair \"X1\" and \"X2\" is split between the block's own layout and the subcell \
             `s`: a pair stands in one diagram, about its axis, as no statement holds a point of \
             one solve against one of another"
                .to_string()
        )]
    );
}

#[test]
fn a_subcell_named_after_a_device_of_the_circuit_is_refused_at_its_name() {
    let mut tree = tree(
        drawing("layout", &[], &[("X1", "cells")], &[]),
        vec![cut("s", drawing("def s", &[], &[], &[]))],
    );
    tree.devices
        .insert("s".to_string(), "an instance of a block".to_string());
    tree.has_subcells = false;
    assert_eq!(
        refusals(&tree),
        [(
            "def s",
            "the subcell `s` is named after an instance of a block in the block's circuit, `s`: \
             the row that calls it places it as an instance of its name, which the placement, \
             the drawing and the flatten would take for the circuit's, so name the subcell \
             otherwise"
                .to_string()
        )]
    );
}

#[test]
fn a_net_that_crosses_a_cut_is_pinned_or_passed_through_and_none_other_pinned() {
    let mut s = cut("s", drawing("def s", &[("M1", "row")], &[], &[]));
    s.ports = [
        ("out", "it is a port of the block"),
        ("tail", "\"M3\", which it doesn't own, joins it"),
        ("vss", "the block's own layout draws metal of it"),
    ]
    .iter()
    .map(|&(net, why)| Port {
        net: net.to_string(),
        why: why.to_string(),
    })
    .collect();
    s.pins = items(&[("out", "out's pin"), ("x", "x's pin")]);
    s.pass_throughs = items(&[("vss", "pass_through")]);
    assert_eq!(
        s.exports(),
        BTreeSet::from(["out", "vss", "x"]),
        "its pins' and its pass-throughs' nets"
    );
    let tree = tree(drawing("layout", &[], &[], &[]), vec![s]);
    assert_eq!(
        refusals(&tree),
        [
            (
                "def s",
                "\"tail\" crosses the cut of the subcell `s`, as \"M3\", which it doesn't own, \
                 joins it: the subcell pins it, or passes it through (`pass_through`), and it \
                 does neither"
                    .to_string()
            ),
            (
                "x's pin",
                "this pin is of \"x\", which crosses no cut of the subcell `s`: nothing on the \
                 other side joins \"x\", no device that it doesn't own, no metal of the rest of \
                 the block's drawing and no port of the block, so no parent would join the pin"
                    .to_string()
            ),
        ]
    );
}

#[test]
fn a_subcell_that_draws_a_pair_itself_or_through_a_callee_has_an_axis() {
    // `s` draws the pair itself, and `t` through `u`, neither with an
    // axis; `u` has one.
    let mut s = cut(
        "s",
        drawing("def s", &[("M1", "row"), ("M2", "row")], &[], &[]),
    );
    s.axis = false;
    let mut t = cut("t", drawing("def t", &[], &[], &[("u", "t's cells", 0)]));
    t.axis = false;
    let u = with_l2r(
        cut(
            "u",
            drawing("def u", &[("M3", "row"), ("M4", "row")], &[], &[]),
        ),
        &["M3", "M4"],
    );
    let mut tree = tree(
        drawing(
            "layout",
            &[],
            &[],
            &[("s", "s's cells", 0), ("t", "t's", 0)],
        ),
        vec![s, t, u],
    );
    tree.pairs = vec![pair("M1", "M2"), pair("M3", "M4")];
    assert_eq!(
        refusals(&tree),
        [
            (
                "def s",
                "the subcell `s` draws the pair \"M1\" and \"M2\", but has no axis: a subcell that \
                 draws a pair has a real vertical axis at its x = 0, in its one frame, through a \
                 row whose pattern has a `|`, or a whole-frame `mirror_y` (without `within`) \
                 pairing their rows and contacts top to bottom"
                    .to_string()
            ),
            (
                "def t",
                "the subcell `t` draws the pair \"M3\" and \"M4\", which the subcell `u` draws, \
                 but has no axis: a subcell that draws a pair has a real vertical axis at its x = \
                 0, in its one frame, through a row whose pattern has a `|` or a row of cells that \
                 calls a subcell with one, or a whole-frame `mirror_y` (without `within`) pairing \
                 their rows and contacts top to bottom"
                    .to_string()
            ),
        ]
    );

    // Verified `top_to_bottom_devices` credits only the pairs whose members
    // both appear there (never an unverified sibling pair), while a quarter
    // turn is still refused.
    tree.subcells[0]
        .top_to_bottom_devices
        .extend(["M1".to_string(), "M2".to_string()]);
    assert_eq!(refusals(&tree).len(), 1, "t is still unverified");
    tree.subcells[1]
        .top_to_bottom_devices
        .extend(["M3".to_string(), "M4".to_string()]);
    assert_eq!(refusals(&tree), []);
    tree.block.calls[0].turn = 90;
    assert_eq!(
        refusals(&tree),
        [(
            "s's cells",
            "the subcell `s` is turned 90, but draws a pair of the schematic's about its axis: a \
             quarter turn would lay its vertical axis across the row's or its horizontal axis \
             upright, where the block's pairs and its fill are mirrored about those axes, so turn \
             it 180, or not at all"
                .to_string()
        )]
    );
}

#[test]
fn a_subcell_that_borrows_a_vertical_axis_without_mirroring_its_pair_is_refused() {
    // `tie` draws an unpaired M5 with `|` (`axis = true`, no pair credits);
    // `core` calls `tie` and draws unmirrored M1 and M2 (`axis = true`,
    // `left_to_right_devices = {}`, `top_to_bottom_devices = {}`).
    let tie = cut("tie", drawing("def tie", &[("M5", "tie row")], &[], &[]));
    let core = cut(
        "core",
        drawing(
            "def core",
            &[("M1", "pair row"), ("M2", "pair row")],
            &[],
            &[("tie", "core's cells", 0)],
        ),
    );
    let mut tree = tree(
        drawing("layout", &[], &[], &[("core", "stage", 0)]),
        vec![tie, core],
    );
    tree.pairs = vec![pair("M1", "M2")];
    let script_refusals: Vec<(At, String)> = tree
        .check_planned(Words::Script)
        .into_iter()
        .map(|r| (r.at, r.message))
        .collect();
    assert_eq!(
        script_refusals,
        [(
            "def core",
            "the subcell `core` draws the pair \"M1\" and \"M2\", but its vertical axis (`|`) \
             does not mirror them as images: mirror \"M1\" and \"M2\" across `|` in a row of its \
             own, or passive rows paired top to bottom with `top_to_bottom(...)` before \
             single-frame `place_rows(..., images = ...)`"
                .to_string()
        )]
    );
}

#[test]
fn a_subcell_states_no_pins_at() {
    let mut s = cut("s", drawing("def s", &[], &[], &[]));
    s.statements = vec![Statement::PinsAt("pins_at")];
    let tree = tree(drawing("layout", &[], &[], &[("s", "cells", 0)]), vec![s]);
    assert_eq!(
        refusals(&tree),
        [(
            "pins_at",
            "`pins_at` in the subcell `s`: a subcell's pins are its placer's to join, at no edge \
             of the block's, and the block's own layout places the block's pins"
                .to_string()
        )]
    );
}

#[test]
fn a_subcells_waiver_covers_a_group_that_it_draws_whole_itself() {
    let waiver = |members: &[&str], at: At| Statement::Waiver {
        members: members.iter().map(|m| m.to_string()).collect(),
        at,
    };
    let mut s = cut(
        "s",
        drawing("def s", &[("M1", "row")], &[], &[("t", "s's cells", 0)]),
    );
    s.statements = vec![
        // Its own: none refused.
        waiver(&["M1"], "own"),
        // `M2`, sorted before `M3`, is the block's.
        waiver(&["M3", "M2", "M1"], "the block's"),
        // `M4`, its callee's, which its waiver doesn't cover.
        waiver(&["M4", "M1"], "its callee's"),
        // `M9`, which no layout draws.
        waiver(&["M1", "M9"], "no one's"),
        // A placed block's group, by its members' paths, which the block
        // draws whole.
        waiver(&["XC/M1", "XC/M2"], "a placed block's"),
    ];
    let t = cut("t", drawing("def t", &[("M4", "row")], &[], &[]));
    let tree = tree(
        drawing(
            "layout",
            &[("M2", "row"), ("M3", "row")],
            &[],
            &[("s", "cells", 0)],
        ),
        vec![s, t],
    );
    let refused = |member: &str, by: &str| {
        format!(
            "`allow_unrelated_conductors` in the subcell `s` waives a matched group whose \
             {member:?} {by} draws: a group that several diagrams draw is waived by the block's \
             own layout alone, as matching measures it on the block's cell, and a subcell's \
             waiver covers its own drawing"
        )
    };
    assert_eq!(
        refusals(&tree),
        [
            ("the block's", refused("M2", "the block's own layout")),
            ("its callee's", refused("M4", "the subcell `t`")),
            ("no one's", refused("M9", "no diagram")),
        ]
    );
}

#[test]
fn a_subcell_that_draws_a_pair_itself_or_through_a_callee_is_turned_no_quarter() {
    // The block turns `s`, which draws a pair, a quarter and `n`, which
    // has an axis and no pair, too; `s` turns `t`, which draws its pair
    // through `u`, three quarters; `v`, paired too, is turned a half.
    let s = with_l2r(
        cut(
            "s",
            drawing(
                "def s",
                &[("M1", "row"), ("M2", "row")],
                &[],
                &[("t", "s's cells", 270)],
            ),
        ),
        &["M1", "M2", "M3", "M4"],
    );
    let n = cut("n", drawing("def n", &[("M5", "row")], &[], &[]));
    let t = with_l2r(
        cut("t", drawing("def t", &[], &[], &[("u", "t's cells", 0)])),
        &["M3", "M4"],
    );
    let u = with_l2r(
        cut(
            "u",
            drawing("def u", &[("M3", "row"), ("M4", "row")], &[], &[]),
        ),
        &["M3", "M4"],
    );
    let v = with_l2r(
        cut(
            "v",
            drawing("def v", &[("M6", "row"), ("M7", "row")], &[], &[]),
        ),
        &["M6", "M7"],
    );
    let mut tree = tree(
        drawing(
            "layout",
            &[],
            &[],
            &[
                ("s", "block's s", 90),
                ("n", "block's n", 90),
                ("v", "block's v", 180),
            ],
        ),
        vec![s, n, t, u, v],
    );
    tree.pairs = vec![pair("M1", "M2"), pair("M3", "M4"), pair("M6", "M7")];
    let turned = |subcell: &str, angle: i64| {
        format!(
            "the subcell `{subcell}` is turned {angle}, but draws a pair of the schematic's about \
             its axis: a quarter turn would lay its vertical axis across the row's or its \
             horizontal axis upright, where the block's pairs and its fill are mirrored about \
             those axes, so turn it 180, or not at all"
        )
    };
    assert_eq!(
        refusals(&tree),
        [
            ("block's s", turned("s", 90)),
            ("s's cells", turned("t", 270)),
        ]
    );
}

#[test]
fn a_subcell_owns_its_own_rows_and_its_callees_at_every_level() {
    let tree = tree(
        drawing("layout", &[("M0", "row")], &[], &[("s", "cells", 0)]),
        vec![
            cut(
                "s",
                drawing("def s", &[("M1", "row")], &[], &[("t", "cells", 0)]),
            ),
            cut(
                "t",
                drawing(
                    "def t",
                    &[("M2", "row")],
                    &[("X1", "cells")],
                    &[("u", "cells", 0)],
                ),
            ),
            cut("u", drawing("def u", &[("M3", "row")], &[], &[])),
        ],
    );
    assert_eq!(tree.owns(0), BTreeSet::from(["M1", "M2", "M3", "X1"]));
    assert_eq!(tree.owns(1), BTreeSet::from(["M2", "M3", "X1"]));
    assert_eq!(tree.owns(2), BTreeSet::from(["M3"]));
}

#[test]
fn the_refusals_come_in_the_order_of_the_rules() {
    // Each rule broken once, but the circuit's two devices that no layout
    // draws, `M9` and `s`: the tree's counts first, then the split pair,
    // then each subcell's own, then the turns. `s` draws `M0`, which the
    // block draws first, and waives it; and `M5` and `M6`, a pair, without
    // an axis.
    let mut s = cut(
        "s",
        drawing(
            "def s",
            &[
                ("M0", "twice"),
                ("M1", "split"),
                ("M5", "row"),
                ("M6", "row"),
            ],
            &[],
            &[],
        ),
    );
    s.axis = false;
    s.ports = vec![Port {
        net: "tail".to_string(),
        why: "it is a port of the block".to_string(),
    }];
    s.pins = items(&[("x", "pin")]);
    s.statements = vec![
        Statement::Waiver {
            members: vec!["M0".to_string()],
            at: "waiver",
        },
        Statement::PinsAt("pins_at"),
    ];
    let p = with_l2r(
        cut(
            "p",
            drawing("def p", &[("M3", "row"), ("M4", "row")], &[], &[]),
        ),
        &["M3", "M4"],
    );
    let mut tree = tree(
        drawing(
            "layout",
            &[("M0", "row"), ("M2", "row")],
            &[],
            &[("s", "cells", 0), ("p", "turn", 90)],
        ),
        vec![s, p],
    );
    tree.devices
        .insert("M9".to_string(), "a MOSFET".to_string());
    tree.devices.insert("s".to_string(), "a MOSFET".to_string());
    tree.pairs = vec![pair("M1", "M2"), pair("M3", "M4"), pair("M5", "M6")];
    // At `def s`: its name, its unpinned port, then its axis, around its
    // pin's.
    assert_eq!(
        places(&tree),
        [
            "twice", "layout", "layout", "split", "def s", "def s", "pin", "def s", "waiver",
            "pins_at", "turn",
        ]
    );
}

// ---- A script's plan and its cuts' runs ----

/// The tree of `the_refusals_come_in_the_order_of_the_rules`, which breaks
/// every rule: `s` with its pins and statements, and `p`.
fn broken() -> Tree<At> {
    let mut s = cut(
        "s",
        drawing(
            "def s",
            &[
                ("M0", "twice"),
                ("M1", "split"),
                ("M5", "row"),
                ("M6", "row"),
            ],
            &[],
            &[],
        ),
    );
    s.axis = false;
    s.ports = vec![Port {
        net: "tail".to_string(),
        why: "it is a port of the block".to_string(),
    }];
    s.pins = items(&[("x", "pin")]);
    s.statements = vec![
        Statement::Waiver {
            members: vec!["M0".to_string()],
            at: "waiver",
        },
        Statement::PinsAt("pins_at"),
    ];
    let mut p = with_l2r(
        cut(
            "p",
            drawing("def p", &[("M3", "row"), ("M4", "row")], &[], &[]),
        ),
        &["M3", "M4"],
    );
    p.pins = items(&[("y", "p's pin")]);
    let mut tree = tree(
        drawing(
            "layout",
            &[("M0", "row"), ("M2", "row")],
            &[],
            &[("s", "cells", 0), ("p", "turn", 90)],
        ),
        vec![s, p],
    );
    tree.devices
        .insert("M9".to_string(), "a MOSFET".to_string());
    tree.devices.insert("s".to_string(), "a MOSFET".to_string());
    tree.pairs = vec![pair("M1", "M2"), pair("M3", "M4"), pair("M5", "M6")];
    tree
}

/// The places of what `refused` refuses.
fn at(refused: Vec<Refusal<At>>) -> Vec<At> {
    refused.into_iter().map(|refusal| refusal.at).collect()
}

#[test]
fn the_plan_holds_every_rule_but_each_cuts_exports_and_statements() {
    let tree = broken();
    assert_eq!(
        at(tree.check_planned(Words::Diagram)),
        [
            "twice", "layout", "layout", "split", "def s", "def s", "turn"
        ]
    );
    // Its unpinned port at the subcell, its stray pin at the pin.
    assert_eq!(
        at(tree.check_ran(0, Words::Diagram)),
        ["def s", "pin", "waiver", "pins_at"]
    );
    assert_eq!(at(tree.check_ran(1, Words::Diagram)), ["p's pin"]);
}

#[test]
fn the_plan_and_each_cuts_run_hold_every_rule_of_the_whole_check_in_its_words() {
    // The whole check's refusals are the plan's and each cut's, each in its
    // own order: the plan's, then each cut's inserted where its subcell's
    // rules stand, as `check` holds them subcell by subcell.
    let tree = broken();
    let message = |refused: Vec<Refusal<At>>| -> Vec<(At, String)> {
        refused.into_iter().map(|r| (r.at, r.message)).collect()
    };
    let mut parts = message(tree.check_planned(Words::Diagram));
    parts.extend(message(tree.check_ran(0, Words::Diagram)));
    parts.extend(message(tree.check_ran(1, Words::Diagram)));
    let mut whole = refusals(&tree);
    parts.sort();
    whole.sort();
    assert_eq!(parts, whole);
}

#[test]
fn a_scripts_refusals_speak_its_words() {
    let tree = broken();
    let planned: Vec<String> = tree
        .check_planned(Words::Script)
        .into_iter()
        .map(|r| r.message)
        .collect();
    assert_eq!(
        planned[1],
        "\"M9\" is drawn by no layout: a script with subcells draws each device and places each \
         instance of its block's circuit exactly once, in `layout()` or in a subcell that it calls"
    );
    assert_eq!(
        planned[3],
        "the pair \"M1\" and \"M2\" is split between the block's own layout and the subcell `s`: \
         a pair stands in one layout, about its axis, as no statement holds a point of one solve \
         against one of another"
    );
    assert_eq!(
        planned[5],
        "the subcell `s` draws the pair \"M5\" and \"M6\", but has no axis: a subcell that draws \
         a pair has a real vertical axis at its x = 0, in its one frame, through a row whose \
         pattern has a `|`, or passive rows paired top to bottom with `top_to_bottom(...)` before \
         single-frame `place_rows(..., images = ...)`"
    );
    let ran: Vec<String> = tree
        .check_ran(0, Words::Script)
        .into_iter()
        .map(|r| r.message)
        .collect();
    assert_eq!(
        ran,
        [
            "\"tail\" crosses the cut of the subcell `s`, as it is a port of the block: the \
             subcell exports it (`export`), and it doesn't",
            "this export is of \"x\", which crosses no cut of the subcell `s`: nothing outside it \
             has \"x\", no device or instance that it doesn't own, no rail of the rest of the \
             block's layout and no port of the block, so no parent would join its pin",
            "`allow_unrelated_conductors` in the subcell `s` waives a matched group whose \"M0\" \
             the block's own layout draws: a group that several layouts draw is waived by the \
             block's own layout alone, as matching measures it on the block's cell, and a \
             subcell's waiver covers its own drawing",
            "`pins_at` in the subcell `s`: a subcell's pins are its placer's to join, at no edge \
             of the block's, and the block's own layout places the block's pins",
        ]
    );
}

#[test]
fn a_scripts_axis_refusal_names_a_row_of_cells_that_places_a_subcell() {
    let mut t = cut("t", drawing("def t", &[], &[], &[("u", "t's cells", 0)]));
    t.axis = false;
    let u = with_l2r(
        cut(
            "u",
            drawing("def u", &[("M3", "row"), ("M4", "row")], &[], &[]),
        ),
        &["M3", "M4"],
    );
    let mut tree = tree(drawing("layout", &[], &[], &[("t", "t's", 0)]), vec![t, u]);
    tree.pairs = vec![pair("M3", "M4")];
    let planned: Vec<String> = tree
        .check_planned(Words::Script)
        .into_iter()
        .map(|r| r.message)
        .collect();
    assert_eq!(
        planned,
        [
            "the subcell `t` draws the pair \"M3\" and \"M4\", which the subcell `u` draws, but \
          has no axis: a subcell that draws a pair has a real vertical axis at its x = 0, in its \
          one frame, through a row whose pattern has a `|` or a row of cells that places a subcell \
          with one, or passive rows paired top to bottom with `top_to_bottom(...)` before \
          single-frame `place_rows(..., images = ...)`"
        ]
    );
}

#[test]
fn a_scripts_call_beyond_the_blocks_depth_names_its_placing() {
    let calls = Calls {
        block: items(&[("a", "a")]),
        subcells: vec![
            Defined {
                name: "a".to_string(),
                calls: items(&[("b", "b")]),
            },
            Defined {
                name: "b".to_string(),
                calls: Vec::new(),
            },
        ],
    };
    let refused: Vec<String> = calls
        .beyond_in(1, Words::Script)
        .into_iter()
        .map(|r| r.message)
        .collect();
    assert_eq!(
        refused,
        [
            "the subcell `b` is placed by the subcell `a`, at level 2 of the block's subcells, but \
          the block's `subcell_depth` is 1, the levels that its build draws: nesting 2 levels \
          deep needs `subcell_depth = 2` on the block (`ledare_block`)"
        ]
    );
    assert_eq!(
        calls.beyond_in(1, Words::Diagram),
        calls.beyond(1),
        "a diagram's words are `beyond`'s"
    );
}

#[test]
fn a_layouts_same_metal_names_devices_of_its_own_rows_or_the_block_any() {
    let same = |members: &[&str], at: At| SameMetal {
        members: members.iter().map(|m| m.to_string()).collect(),
        none: true,
        at,
    };
    let statements = [
        // Its own: none refused.
        same(&["M1", "M2"], "own"),
        // `M3`, which the block draws.
        same(&["M1", "M3"], "the block's"),
        // `M9`, which no layout draws.
        same(&["M9"], "no one's"),
        // A placed block's members, by their paths, and a name of no device,
        // which the rule leaves to other checks.
        same(&["XC/M1", "MX"], "no device"),
    ];
    let circuit = |d: &str| ["M1", "M2", "M3", "M9"].contains(&d);
    let subcell = Rowed {
        name: "the subcell `s`",
        own: BTreeSet::from(["M1", "M2"]),
        others: BTreeMap::from([("M3", "the block's own layout")]),
        block: false,
        tree: true,
        groups: Vec::new(),
        block_none: None,
    };
    let refused = |rowed: &Rowed, words: Words| -> Vec<(At, String)> {
        same_metal_refused(rowed, &statements, circuit, words)
            .into_iter()
            .map(|r| (r.at, r.message))
            .collect()
    };
    assert_eq!(
        refused(&subcell, Words::Diagram),
        [
            (
                "the block's",
                "`same_metal` in the subcell `s` names \"M3\", which the block's own layout \
                 draws: a subcell states the same metal of the members of a group that its own \
                 rows draw, and a group that other diagrams draw too is the block's own layout's \
                 to state whole, as its cell holds every diagram's gates"
                    .to_string()
            ),
            (
                "no one's",
                "\"M9\" is in no row of transistors of the diagram".to_string()
            ),
        ]
    );
    assert_eq!(
        refused(&subcell, Words::Script)
            .into_iter()
            .map(|(_, message)| message)
            .collect::<Vec<_>>(),
        [
            "`same_metal` in the subcell `s` names \"M3\", which the block's own layout draws: a \
             subcell states the same metal of the members of a group that its own rows draw, and \
             a group that other layouts draw too is the block's own layout's to state whole, as \
             its cell holds every layout's gates",
            "\"M9\" is in no row of transistors of the layout",
        ]
    );
    // The block's own layout names a device that a subcell draws, but none
    // that no layout draws.
    let block = Rowed {
        name: "the block's own layout",
        own: BTreeSet::from(["M3"]),
        others: BTreeMap::from([("M1", "the subcell `s`"), ("M2", "the subcell `s`")]),
        block: true,
        tree: true,
        groups: Vec::new(),
        block_none: None,
    };
    assert_eq!(
        refused(&block, Words::Diagram),
        [(
            "no one's",
            "\"M9\" is in no row of transistors of the block's own layout or of its subcells"
                .to_string()
        )]
    );
}

#[test]
fn a_subcells_same_metal_names_every_member_of_a_split_group_that_it_draws() {
    // The group M1/M2/M3: the subcell `s` draws M1 and M2, the block M3.
    let same = |members: &[&str], at: At| SameMetal {
        members: members.iter().map(|m| m.to_string()).collect(),
        none: true,
        at,
    };
    let statements = [
        // Every member that it draws.
        same(&["M1", "M2"], "both"),
        // M1 alone, though it draws M2 too.
        same(&["M1"], "one"),
        // M4/M5, a group that it draws whole, named whole: today's rule.
        same(&["M4", "M5"], "whole"),
        // Part of M4/M5, which it draws whole.
        same(&["M4"], "part of a whole"),
    ];
    let circuit = |d: &str| ["M1", "M2", "M3", "M4", "M5"].contains(&d);
    let group = |members: &[&'static str]| members.iter().copied().collect::<BTreeSet<_>>();
    let rowed = |block_none: Option<Vec<BTreeSet<&'static str>>>| Rowed {
        name: "the subcell `s`",
        own: BTreeSet::from(["M1", "M2", "M4", "M5"]),
        others: BTreeMap::from([("M3", "the block's own layout")]),
        block: false,
        tree: true,
        groups: vec![asking(&["M1", "M2", "M3"]), asking(&["M4", "M5"])],
        block_none,
    };
    let refused = |rowed: &Rowed, words: Words| -> Vec<(At, String)> {
        same_metal_refused(rowed, &statements, circuit, words)
            .into_iter()
            .map(|r| (r.at, r.message))
            .collect()
    };
    let one = (
        "one",
        "`same_metal` in the subcell `s` names part of the matched group M1/M2/M3, but not \
         \"M2\", which its own rows draw too: a subcell's statement over part of a group names \
         every member that it draws, and a group that it draws whole, whole"
            .to_string(),
    );
    let whole = (
        "part of a whole",
        "`same_metal` in the subcell `s` names part of the matched group M4/M5, but not \"M5\", \
         which its own rows draw too: a subcell's statement over part of a group names every \
         member that it draws, and a group that it draws whole, whole"
            .to_string(),
    );
    // The block's own layout states M1/M2/M3 at "none".
    let stated = rowed(Some(vec![group(&["M1", "M2", "M3"])]));
    assert_eq!(
        refused(&stated, Words::Diagram),
        [one.clone(), whole.clone()]
    );
    // It states nothing: the statement over part of M1/M2/M3 is refused.
    let unstated = rowed(Some(Vec::new()));
    assert_eq!(
        refused(&unstated, Words::Diagram),
        [
            (
                "both",
                "`same_metal` in the subcell `s` names part of the matched group M1/M2/M3, which \
                 the block's own layout doesn't state at coverage \"none\": a subcell's statement \
                 holds its own routing off the members that it draws, and the block's own layout \
                 states the group whole at \"none\", which holds the block's routing and checks \
                 the whole group's coverage"
                    .to_string()
            ),
            one.clone(),
            whole.clone(),
        ]
    );
    // Its statements unknown, as of a script's subcell, whose block's
    // `Layout.finish` holds it.
    assert_eq!(refused(&rowed(None), Words::Script), [one, whole]);
}

/// A matched group of `members` that asks for the same metal.
fn asking(members: &[&'static str]) -> MatchedGroup<'static> {
    MatchedGroup {
        members: members.iter().copied().collect(),
        same_metal: true,
    }
}

/// A matched group of `members` that doesn't ask for the same metal.
fn minimal(members: &[&'static str]) -> MatchedGroup<'static> {
    MatchedGroup {
        members: members.iter().copied().collect(),
        same_metal: false,
    }
}

#[test]
fn a_statement_of_the_same_metal_means_an_exact_group_first_whatever_the_order() {
    let set = |members: &[&'static str]| members.iter().copied().collect::<BTreeSet<_>>();
    let pair = set(&["M1", "M2"]);
    let trio = set(&["M1", "M2", "M3"]);
    for groups in [
        vec![asking(&["M1", "M2"]), asking(&["M1", "M2", "M3"])],
        vec![asking(&["M1", "M2", "M3"]), asking(&["M1", "M2"])],
    ] {
        // The pair whole, in a cut, at either coverage, though the trio
        // holds it too.
        for (cut, none) in [(true, true), (true, false), (false, true), (false, false)] {
            assert_eq!(same_metal_group(&pair, &groups, cut, none), Meant::Whole);
        }
        // M1 alone: part of both, the pair first, in a cut at "none".
        assert_eq!(
            same_metal_group(&set(&["M1"]), &groups, true, true),
            Meant::Part(vec![&pair, &trio])
        );
        assert_eq!(
            same_metal_group(&set(&["M1"]), &groups, true, false),
            Meant::PartEqual(&pair)
        );
        assert_eq!(
            same_metal_group(&set(&["M1"]), &groups, false, true),
            Meant::PartOutsideCut(&pair)
        );
    }
    // An exact group that doesn't ask for the same metal masks no larger one
    // that does, of a cut's "none"; a leaf's, and "equal", stay exact.
    for groups in [
        vec![minimal(&["M1", "M2"]), asking(&["M1", "M2", "M3"])],
        vec![asking(&["M1", "M2", "M3"]), minimal(&["M1", "M2"])],
    ] {
        assert_eq!(
            same_metal_group(&pair, &groups, true, true),
            Meant::Part(vec![&trio])
        );
        for (cut, none) in [(false, true), (true, false)] {
            assert_eq!(
                same_metal_group(&pair, &groups, cut, none),
                Meant::NotAsking(&pair)
            );
        }
    }
    assert_eq!(
        same_metal_group(&set(&["M1"]), &[minimal(&["M1", "M2"])], true, true),
        Meant::PartNotAsking(&pair)
    );
    assert_eq!(
        same_metal_group(&set(&["M1", "M4"]), &[asking(&["M1", "M2"])], true, true),
        Meant::NoGroup
    );
}

#[test]
fn a_subcells_part_of_overlapping_groups_is_held_alike_in_either_order() {
    let same = |members: &[&str], none: bool, at: At| SameMetal {
        members: members.iter().map(|m| m.to_string()).collect(),
        none,
        at,
    };
    let circuit = |d: &str| ["M1", "M2", "M3"].contains(&d);
    let set = |members: &[&'static str]| members.iter().copied().collect::<BTreeSet<_>>();
    for groups in [
        vec![asking(&["M1", "M2"]), asking(&["M1", "M2", "M3"])],
        vec![asking(&["M1", "M2", "M3"]), asking(&["M1", "M2"])],
    ] {
        // The subcell draws M1 and M2, the block M3.
        let rowed = |block_none: Vec<BTreeSet<&'static str>>| Rowed {
            name: "the subcell `s`",
            own: BTreeSet::from(["M1", "M2"]),
            others: BTreeMap::from([("M3", "the block's own layout")]),
            block: false,
            tree: true,
            groups: groups.clone(),
            block_none: Some(block_none),
        };
        let refused = |rowed: &Rowed, statements: &[SameMetal<At>]| -> Vec<At> {
            same_metal_refused(rowed, statements, circuit, Words::Diagram)
                .into_iter()
                .map(|r| r.at)
                .collect()
        };
        // The pair whole, at "equal", which it draws whole: as on main,
        // whatever the block states of the trio.
        let whole = [same(&["M1", "M2"], false, "pair")];
        assert!(refused(&rowed(Vec::new()), &whole).is_empty());
        // At "none", the pair whole too, not part of the trio.
        let whole = [same(&["M1", "M2"], true, "pair")];
        assert!(refused(&rowed(Vec::new()), &whole).is_empty());
        // M1 alone: part of the pair, which it draws whole, and of the trio,
        // of which it draws M2 too; refused either way, in either order.
        let one = [same(&["M1"], true, "one")];
        assert_eq!(
            refused(&rowed(vec![set(&["M1", "M2", "M3"])]), &one),
            ["one"]
        );
    }
    // M1 alone, where the subcell draws M1 and the block M2 and M3: part of
    // both, held where the block states either whole, in either order.
    for groups in [
        vec![asking(&["M1", "M2"]), asking(&["M1", "M3"])],
        vec![asking(&["M1", "M3"]), asking(&["M1", "M2"])],
    ] {
        let rowed = |block_none: Vec<BTreeSet<&'static str>>| Rowed {
            name: "the subcell `s`",
            own: BTreeSet::from(["M1"]),
            others: BTreeMap::from([
                ("M2", "the block's own layout"),
                ("M3", "the block's own layout"),
            ]),
            block: false,
            tree: true,
            groups: groups.clone(),
            block_none: Some(block_none),
        };
        let one = [same(&["M1"], true, "one")];
        for stated in [set(&["M1", "M2"]), set(&["M1", "M3"])] {
            assert!(
                same_metal_refused(&rowed(vec![stated]), &one, circuit, Words::Diagram).is_empty()
            );
        }
        let unstated = same_metal_refused(&rowed(Vec::new()), &one, circuit, Words::Diagram);
        assert_eq!(unstated.len(), 1);
        assert!(
            unstated[0]
                .message
                .contains("the matched group M1/M2, which the block's own"),
            "{}",
            unstated[0].message
        );
    }
}

#[test]
fn a_parts_eligible_groups_are_those_of_which_it_names_all_that_it_draws() {
    // The subcell draws M1, M2 and M3, and names M1: part of M1/M4, of
    // which another drawing draws M4, but not of M1/M2/M4, as it leaves out
    // M2, nor of M1/M3, which it draws whole.
    let set = |members: &[&'static str]| members.iter().copied().collect::<BTreeSet<_>>();
    let (one, two, three) = (
        set(&["M1", "M4"]),
        set(&["M1", "M2", "M4"]),
        set(&["M1", "M3"]),
    );
    let own = set(&["M1", "M2", "M3"]);
    let part = [&one, &two, &three];
    assert_eq!(eligible_groups(&set(&["M1"]), &part, &own), [&one]);
    // The block's statement of M1/M2/M4 alone doesn't hold it; of M1/M4
    // it does.
    let refused = part_refused(
        "the subcell `s`",
        &set(&["M1"]),
        &part,
        &own,
        Some(std::slice::from_ref(&two)),
    );
    assert!(refused.is_some_and(|m| m.contains("M1/M4, which the block's own")));
    assert_eq!(
        part_refused(
            "the subcell `s`",
            &set(&["M1"]),
            &part,
            &own,
            Some(std::slice::from_ref(&one))
        ),
        None
    );
}

#[test]
fn a_subcell_among_other_cells_stands_alone_where_it_has_an_axis_or_draws_a_pair_member() {
    // `bit0` and `bit1`, without axes, beside each other and `X9` in one
    // row; `core`, with one, beside `bit2`; `half`, without one, drawing
    // M1, whose pair's M2 the block draws, beside `bit3`.
    let bit = |name: &str, device: &'static str, at: At| Cut {
        axis: false,
        ..cut(name, drawing(at, &[(device, at)], &[], &[]))
    };
    let mut found = tree(
        drawing("block", &[("M2", "m2 row")], &[("X9", "bits")], &[]),
        vec![
            bit("bit0", "M10", "def bit0"),
            bit("bit1", "M11", "def bit1"),
            cut(
                "core",
                drawing("def core", &[("M12", "def core")], &[], &[]),
            ),
            bit("bit2", "M13", "def bit2"),
            bit("half", "M1", "def half"),
            bit("bit3", "M14", "def bit3"),
        ],
    );
    found.pairs = vec![pair("M1", "M2")];
    let rows = [
        Among {
            subcells: vec!["bit0".to_string(), "bit1".to_string()],
            at: "bits",
        },
        Among {
            subcells: vec!["core".to_string(), "bit2".to_string()],
            at: "cores",
        },
        Among {
            subcells: vec!["half".to_string(), "bit3".to_string()],
            at: "halves",
        },
    ];
    let refused: Vec<(At, String)> = found
        .among_refused(&rows)
        .into_iter()
        .map(|r| (r.at, r.message))
        .collect();
    assert_eq!(
        refused,
        [
            (
                "cores",
                "the subcell `core` stands among other cells of its row of cells, but has an axis \
                 of its own, at its x = 0, which the row's centring among other cells would move \
                 off the row's: a subcell with an axis, or one that draws a member of a pair, \
                 stands alone in its row, its call the row's whole pattern"
                    .to_string()
            ),
            (
                "halves",
                "the subcell `half` stands among other cells of its row of cells, but draws \
                 \"M1\", a member of the pair \"M1\" and \"M2\" of the schematic's, whose place \
                 against the block's axis, on which the pair's symmetry rests, the row keeps, \
                 where the centring among other cells would decide it silently: a subcell with \
                 an axis, or one that draws a member of a pair, stands alone in its row, its \
                 call the row's whole pattern"
                    .to_string()
            ),
        ]
    );
}

// ---- A capacitor drawn in part ----

/// `drawing` with `units`, each a capacitor's name, the units that its rows
/// hold, whether they turn them a quarter, and its first row.
fn with_units(mut drawing: Drawing<At>, units: &[(&str, i64, bool, At)]) -> Drawing<At> {
    drawing.units = units
        .iter()
        .map(|&(name, count, quarter, at)| Units {
            name: name.to_string(),
            count,
            quarter,
            at,
        })
        .collect();
    drawing
}

/// A tree whose circuit has the capacitor C of `multiplier` units, square
/// where `square` says, beside what its layouts draw.
fn with_capacitor(mut tree: Tree<At>, multiplier: i64, square: bool) -> Tree<At> {
    tree.devices
        .insert("C".to_string(), "a capacitor".to_string());
    tree.capacitors
        .insert("C".to_string(), Capacitor { multiplier, square });
    tree
}

/// The block draws 1 unit of C, a subcell `s` 1 and its callee `t` 1, and
/// a sibling `u` 1: the four units of a capacitor of four.
fn nested_units(counts: [i64; 4]) -> Tree<At> {
    let [block, s, t, u] = counts;
    with_capacitor(
        tree(
            with_units(
                drawing(
                    "layout",
                    &[("M1", "row M1")],
                    &[],
                    &[("s", "row s", 0), ("u", "row u", 0)],
                ),
                &[("C", block, false, "layout's units")],
            ),
            vec![
                cut(
                    "s",
                    with_units(
                        drawing("def s", &[], &[], &[("t", "row t", 0)]),
                        &[("C", s, false, "s's units")],
                    ),
                ),
                cut(
                    "t",
                    with_units(
                        drawing("def t", &[], &[], &[]),
                        &[("C", t, false, "t's units")],
                    ),
                ),
                cut(
                    "u",
                    with_units(
                        drawing("def u", &[], &[], &[]),
                        &[("C", u, false, "u's units")],
                    ),
                ),
            ],
        ),
        4,
        false,
    )
}

#[test]
fn a_capacitor_in_rows_of_units_stands_in_part_in_several_layouts_that_sum_to_its_multiplier() {
    assert_eq!(refusals(&nested_units([1, 1, 1, 1])), []);
    // Each subcell owns what its own rows draw of it, and what its callees
    // do.
    let tree = nested_units([1, 1, 1, 1]);
    assert!(tree.owns(0).contains("C"));
    assert!(tree.owns(1).contains("C"));
}

#[test]
fn a_capacitors_units_that_sum_to_other_than_its_multiplier_are_refused_naming_each_layout() {
    assert_eq!(
        refusals(&nested_units([1, 2, 1, 1])),
        [(
            "layout",
            "\"C\" has 4 units in the schematic, but the diagrams that draw it in rows of \
             capacitor units draw 5 between them, 1 in the block's own layout, 2 in the subcell \
             `s`, 1 in the subcell `t`, 1 in the subcell `u`: a capacitor drawn in part draws as \
             many units in all as its multiplier"
                .to_string()
        )]
    );
    // Too few too, the block drawing none of its own.
    let mut tree = nested_units([1, 1, 1, 1]);
    tree.block.units.clear();
    assert_eq!(places(&tree), ["layout"]);
}

#[test]
fn a_subcell_that_alone_draws_fewer_units_than_the_multiplier_draws_it_in_part() {
    // `s` alone draws 3 of C's 4 units.
    let mut tree = nested_units([0, 3, 0, 0]);
    tree.block.units.clear();
    tree.subcells[1].drawing.units.clear();
    tree.subcells[2].drawing.units.clear();
    assert_eq!(places(&tree), ["layout"]);
    // All of them, or more, are its rows' placement's to count.
    tree.subcells[0].drawing.units[0].count = 5;
    assert_eq!(refusals(&tree), []);
}

#[test]
fn a_capacitor_that_the_blocks_own_layout_alone_draws_in_units_is_its_rows_to_count() {
    let tree = with_capacitor(
        tree(
            with_units(
                drawing("layout", &[], &[], &[]),
                &[("C", 3, false, "layout's units")],
            ),
            Vec::new(),
        ),
        4,
        false,
    );
    assert_eq!(refusals(&tree), []);
}

#[test]
fn a_capacitor_in_a_row_of_its_own_and_in_units_elsewhere_is_refused_naming_both() {
    let mut tree = nested_units([1, 1, 1, 1]);
    // The subcell `u` draws C whole, in a row of its own, rather than in
    // units.
    tree.subcells[2].drawing.units.clear();
    tree.subcells[2].drawing.devices = items(&[("C", "u's capacitor")]);
    let refused = refusals(&tree);
    assert!(
        refused.contains(&(
            "u's capacitor",
            "\"C\" is drawn by a row of its own in the subcell `u`, and the block's own layout \
             draws units of it in rows of capacitor units: a capacitor that a row of its own \
             draws is whole, in one diagram, and only one that rows of capacitor units alone \
             draw stands in part in several, each some of its units"
                .to_string()
        )),
        "{refused:?}"
    );
    // The other way round: the block draws it whole, a subcell in units.
    let mut tree = nested_units([0, 4, 0, 0]);
    tree.block.units.clear();
    tree.block.devices = items(&[("M1", "row M1"), ("C", "layout's capacitor")]);
    tree.subcells[1].drawing.units.clear();
    tree.subcells[2].drawing.units.clear();
    assert_eq!(
        refusals(&tree),
        [(
            "s's units",
            "\"C\" is drawn by a row of its own in the block's own layout, and the subcell `s` \
             draws units of it in rows of capacitor units: a capacitor that a row of its own \
             draws is whole, in one diagram, and only one that rows of capacitor units alone \
             draw stands in part in several, each some of its units"
                .to_string()
        )]
    );
}

/// `nested_units` of a capacitor that isn't square, `s`'s and `u`'s rows
/// turning their units a quarter where `quarters` says, `s` placed turned
/// `turn`.
fn turned_units(quarters: [bool; 4], turn: i64) -> Tree<At> {
    let mut tree = nested_units([1, 1, 1, 1]);
    tree.capacitors.get_mut("C").expect("C").square = false;
    tree.block.units[0].quarter = quarters[0];
    for (k, quarter) in quarters[1..].iter().enumerate() {
        tree.subcells[k].drawing.units[0].quarter = *quarter;
    }
    tree.block.calls[0].turn = turn;
    tree
}

#[test]
fn a_capacitor_that_isnt_square_stands_one_quarter_turn_parity_across_its_layouts() {
    // Upright everywhere; and a quarter everywhere.
    assert_eq!(refusals(&turned_units([false; 4], 0)), []);
    assert_eq!(refusals(&turned_units([true; 4], 180)), []);
    // `s` turned a quarter, and its callee `t` with it, their units upright
    // in their own frames, the block's and `u`'s a quarter in theirs: all
    // stand turned a quarter, a quarter and three quarters alike.
    assert_eq!(refusals(&turned_units([true, false, false, true], 90)), []);
    assert_eq!(refusals(&turned_units([true, false, false, true], 270)), []);
    // `u` upright while the others stand turned.
    assert_eq!(
        refusals(&turned_units([true, false, false, false], 90)),
        [(
            "u's units",
            "\"C\" isn't square, but its units in the block's own layout stand turned a quarter \
             in the block's frame and those in the subcell `u` don't, each diagram's rows' turn \
             composed with the turns of the rows of cells that place it: turn them alike, a \
             quarter and three quarters alike, as LVS compares one width and one length for all \
             of a capacitor's units"
                .to_string()
        )]
    );
    // A square one stands at any turns.
    let mut tree = turned_units([true, false, false, false], 90);
    tree.capacitors.get_mut("C").expect("C").square = true;
    assert_eq!(refusals(&tree), []);
}

#[test]
fn a_pair_whose_member_stands_in_part_in_several_layouts_is_split() {
    // C's units in `s` and `t` and its image D in `s`'s rows alone.
    let mut tree = nested_units([0, 3, 1, 0]);
    tree.block.units.clear();
    tree.subcells[2].drawing.units.clear();
    tree.subcells[0].drawing.devices = items(&[("D", "s's D")]);
    tree.devices
        .insert("D".to_string(), "a capacitor".to_string());
    tree.pairs = vec![pair("C", "D")];
    assert_eq!(
        refusals(&tree),
        [(
            "t's units",
            "the pair \"C\" and \"D\" is split between the subcell `s` and the subcell `t`: a \
             pair stands in one diagram, about its axis, as no statement holds a point of one \
             solve against one of another"
                .to_string()
        )]
    );
}

/// C and its image D, four units each, drawn in tiles: `s` draws `s_units`
/// of each, its callee `t` `t_units`, each with an axis.
fn paired_tiles(s_units: (i64, i64), t_units: (i64, i64)) -> Tree<At> {
    let mut tree = nested_units([0, s_units.0, t_units.0, 0]);
    tree.block.units.clear();
    tree.subcells[2].drawing.units.clear();
    tree.subcells[0]
        .drawing
        .units
        .push(units("D", s_units.1, "s's D units"));
    tree.subcells[1]
        .drawing
        .units
        .push(units("D", t_units.1, "t's D units"));
    tree.devices
        .insert("D".to_string(), "a capacitor".to_string());
    tree.capacitors.insert(
        "D".to_string(),
        Capacitor {
            multiplier: s_units.1 + t_units.1,
            square: false,
        },
    );
    tree.pairs = vec![pair("C", "D")];
    for k in [0, 1] {
        tree.subcells[k].axis = true;
        tree.subcells[k]
            .left_to_right_devices
            .extend(["C".to_string(), "D".to_string()]);
    }
    tree
}

fn units(name: &str, count: i64, at: At) -> Units<At> {
    Units {
        name: name.to_string(),
        count,
        quarter: false,
        at,
    }
}

#[test]
fn a_pair_stands_in_tiles_each_drawing_as_many_units_of_each_member() {
    // `s` and `t` draw two units of C and two of D each: no split.
    assert_eq!(refusals(&paired_tiles((2, 2), (2, 2))), []);
    // `t` draws two of C and one of D: refused at `t`'s row of C's units.
    assert_eq!(
        refusals(&paired_tiles((2, 2), (2, 1))),
        [(
            "t's units",
            "the subcell `t` draws 2 units of \"C\" and 1 of \"D\", a pair of the schematic's \
             that several diagrams draw: each diagram that draws units of a pair's member draws \
             as many of the other, its mirrored rows of units and its tiles picturing the pair \
             about its axis"
                .to_string()
        )]
    );
}

#[test]
fn a_subcell_waives_a_group_only_where_its_own_rows_draw_every_unit_of_every_member() {
    let waiving = |tree: &mut Tree<At>, k: usize, members: &[&str]| {
        tree.subcells[k].statements = vec![Statement::Waiver {
            members: members.iter().map(|m| m.to_string()).collect(),
            at: "waiver",
        }];
    };
    // `t` draws one unit of C, its placer `s` another: `t`'s waiver of C's
    // group is refused, and so is `s`'s, which holds C through its callee.
    let mut tree = nested_units([0, 3, 1, 0]);
    tree.block.units.clear();
    tree.subcells[2].drawing.units.clear();
    waiving(&mut tree, 1, &["C"]);
    assert_eq!(
        refusals(&tree),
        [(
            "waiver",
            "`allow_unrelated_conductors` in the subcell `t` waives a matched group whose \"C\" \
             the subcell `s` draws: a group that several diagrams draw is waived by the block's \
             own layout alone, as matching measures it on the block's cell, and a subcell's \
             waiver covers its own drawing"
                .to_string()
        )]
    );
    let mut tree = nested_units([0, 3, 1, 0]);
    tree.block.units.clear();
    tree.subcells[2].drawing.units.clear();
    waiving(&mut tree, 0, &["C"]);
    assert_eq!(places(&tree), ["waiver"]);
    // Every unit in `s`'s own rows: its waiver stands.
    let mut tree = nested_units([0, 4, 0, 0]);
    tree.block.units.clear();
    tree.subcells[1].drawing.units.clear();
    tree.subcells[2].drawing.units.clear();
    waiving(&mut tree, 0, &["C"]);
    assert_eq!(refusals(&tree), []);
}
