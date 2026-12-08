// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The advice's decision on findings and source layouts made up for it,
//! one scenario each; cells_tests.rs's `advice_*` tests state its edits on
//! real statements, through `Layout.state`'s checks, and check them again.

use super::*;
use crate::{Finding, Unnamed, Via};

fn text(s: &str) -> String {
    s.to_string()
}

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| text(s)).collect()
}

fn finding(item: &str, vias: Vec<Via>, unnamed: Vec<Unnamed>) -> Finding {
    Finding {
        item: text(item),
        x_um: 0.0,
        y_um: 0.0,
        context: String::new(),
        vias,
        unnamed,
        edits: Vec::new(),
    }
}

fn via(name: &str, cell: &str, block: &str, subcell: &str, net: &str) -> Via {
    Via {
        name: text(name),
        block: text(block),
        subcell: text(subcell),
        net: text(net),
        cell: text(cell),
    }
}

fn unnamed(cell: &str, block: &str, subcell: &str, net: &str) -> Unnamed {
    Unnamed {
        block: text(block),
        subcell: text(subcell),
        net: text(net),
        cuts: 1,
        cell: text(cell),
    }
}

fn recorded(subcell: &str, nets: &[&str], at: &[(&str, Option<&str>)]) -> Recorded {
    Recorded {
        subcell: text(subcell),
        nets: texts(nets),
        why: text("w"),
        at: at.iter().map(|(v, n)| (text(v), n.map(text))).collect(),
        heads: Vec::new(),
    }
}

fn sources(cell: &str, source: Source) -> BTreeMap<String, Source> {
    BTreeMap::from([(text(cell), source)])
}

fn whole(edits: &[Edit]) -> Vec<&Whole> {
    edits
        .iter()
        .filter_map(|e| match e {
            Edit::Whole(w) => Some(w),
            _ => None,
        })
        .collect()
}

fn alone(edits: &[Edit]) -> Vec<&Alone> {
    edits
        .iter()
        .filter_map(|e| match e {
            Edit::Alone(a) => Some(a),
            _ => None,
        })
        .collect()
}

/// Across cut layers: a cut that no via drew on clk's via2 states clk
/// whole, which covers the routing's via1 of clk too, in both findings,
/// and no finding states that via alone.
#[test]
fn a_cut_that_no_via_drew_states_its_net_whole_on_every_layer() {
    let mut found = vec![
        finding("clk: via1", vec![via("t", "top", "", "", "clk")], vec![]),
        finding("clk: via2", vec![], vec![unnamed("top", "", "", "clk")]),
    ];
    advise(&mut found, &sources("top", Source::default()));
    for f in &found {
        assert!(alone(&f.edits).is_empty(), "{:?}", f.edits);
        let w = whole(&f.edits);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].nets, ["clk"]);
        assert_eq!(w[0].items, ["clk: via2"]);
    }
    // Without the cut that no via drew, the via is stated alone.
    let mut found = vec![finding(
        "clk: via1",
        vec![via("t", "top", "", "", "clk")],
        vec![],
    )];
    advise(&mut found, &sources("top", Source::default()));
    assert_eq!(alone(&found[0].edits)[0].vias[0].name, "t");
    assert!(whole(&found[0].edits).is_empty());
}

/// A statement of a stick diagram's drawing that names a via of a net
/// stated whole drops that via's `cuts = "one"`, and keeps the other net's;
/// a subcell's drawing is a reach of its own.
#[test]
fn a_net_stated_whole_drops_the_cuts_of_its_vias() {
    let source = Source {
        statements: vec![
            recorded(
                "",
                &["clk", "data"],
                &[("s1", Some("clk")), ("s2", Some("data"))],
            ),
            recorded("first", &["clk"], &[("s3", Some("clk"))]),
        ],
        ..Default::default()
    };
    let mut found = vec![finding(
        "clk: via1",
        vec![],
        vec![unnamed("top", "", "", "clk")],
    )];
    advise(&mut found, &sources("top", source));
    let w = whole(&found[0].edits);
    assert_eq!(
        (w[0].subcell.as_str(), w[0].dropped.clone()),
        ("", texts(&["s1"]))
    );
}

/// A stick diagram's net stated whole drops the `head_cuts` of each head of
/// it that its statements name by their pins, apart from its vias' `cuts`,
/// as Stick refuses either on a net of `single_cuts`; a procedural layout's
/// entry loses a head from its `at` as it loses a via.
#[test]
fn a_net_stated_whole_drops_the_head_cuts_of_its_heads() {
    let stated = || {
        let mut s = recorded(
            "",
            &["clk"],
            &[("s1", Some("clk")), ("pmos.clk.gate.1", Some("clk"))],
        );
        s.heads = texts(&["pmos.clk.gate.1"]);
        s
    };
    let unnamed_clk = || {
        vec![finding(
            "clk: via1",
            vec![],
            vec![unnamed("top", "", "", "clk")],
        )]
    };
    let mut found = unnamed_clk();
    let source = Source {
        statements: vec![stated()],
        ..Default::default()
    };
    advise(&mut found, &sources("top", source));
    let w = whole(&found[0].edits);
    assert_eq!(
        (w[0].dropped.clone(), w[0].dropped_heads.clone()),
        (texts(&["s1"]), texts(&["pmos.clk.gate.1"]))
    );
    let mut found = unnamed_clk();
    let source = Source {
        procedural: true,
        statements: vec![stated()],
        ..Default::default()
    };
    advise(&mut found, &sources("top", source));
    let w = whole(&found[0].edits);
    assert!(w[0].dropped_heads.is_empty());
    assert_eq!(w[0].entries[0].remove_at, texts(&["pmos.clk.gate.1", "s1"]));
}

/// A net's mirror image is stated with it, and a via of the image is
/// covered, not stated alone; a net whose image is stated whole already is
/// stated whole too, rather than by its vias.
#[test]
fn a_net_is_stated_whole_with_its_mirror_image() {
    let images = BTreeMap::from([(text("i1"), text("i2")), (text("i2"), text("i1"))]);
    let source = Source {
        images: images.clone(),
        statements: vec![recorded("", &["i2"], &[("v3", Some("i2"))])],
        ..Default::default()
    };
    let mut found = vec![
        finding("i1: via1", vec![], vec![unnamed("top", "", "", "i1")]),
        finding("i2: via1", vec![via("v2", "top", "", "", "i2")], vec![]),
    ];
    advise(&mut found, &sources("top", source));
    for f in &found {
        assert!(alone(&f.edits).is_empty());
        let w = whole(&f.edits);
        assert_eq!(w[0].nets, ["i1", "i2"]);
        assert_eq!(w[0].mirrored, [(text("i2"), text("i1"))]);
        assert_eq!(w[0].dropped, ["v3"]);
    }
    let source = Source {
        images,
        statements: vec![recorded("", &["i1"], &[])],
        ..Default::default()
    };
    let mut found = vec![finding(
        "i2: via1",
        vec![via("v2", "top", "", "", "i2")],
        vec![],
    )];
    advise(&mut found, &sources("top", source));
    let w = whole(&found[0].edits);
    assert_eq!(w[0].nets, ["i2"]);
    assert_eq!(w[0].mirrored, [(text("i2"), text("i1"))]);
    assert!(alone(&found[0].edits).is_empty());
}

/// A procedural layout's parameters state a net whole in every drawing: a
/// cut that no via drew in subcell first covers a via of subcell second,
/// and the parameters' entry that names vias of the net, given back from
/// the drawings' records with the subcells' paths, loses them; an entry of
/// two nets keeps the other's.
#[test]
fn a_procedural_layout_s_entries_lose_the_net_stated_whole() {
    let source = Source {
        procedural: true,
        statements: vec![
            recorded("", &["clk"], &[("landing2", Some("clk"))]),
            recorded("second", &["clk"], &[("tap", Some("clk"))]),
            recorded(
                "",
                &["data", "clk"],
                &[("clk_landing", Some("clk")), ("data_landing", Some("data"))],
            ),
        ],
        ..Default::default()
    };
    let mut found = vec![
        finding(
            "clk: via1",
            vec![],
            vec![unnamed("top", "", "first", "clk")],
        ),
        finding(
            "clk: via2",
            vec![via("landing", "top", "", "second", "clk")],
            vec![],
        ),
    ];
    advise(&mut found, &sources("top", source));
    for f in &found {
        assert!(alone(&f.edits).is_empty());
        let w = whole(&f.edits);
        assert_eq!(
            (w[0].subcell.as_str(), w[0].nets.clone()),
            ("", texts(&["clk"]))
        );
        assert_eq!(
            w[0].entries,
            [
                EntryEdit {
                    nets: texts(&["clk"]),
                    why: text("w"),
                    at: texts(&["landing2", "second/tap"]),
                    remove_nets: texts(&["clk"]),
                    remove_at: texts(&["landing2", "second/tap"]),
                },
                EntryEdit {
                    nets: texts(&["clk", "data"]),
                    why: text("w"),
                    at: texts(&["clk_landing", "data_landing"]),
                    remove_nets: texts(&["clk"]),
                    remove_at: texts(&["clk_landing"]),
                },
            ]
        );
    }
}

/// A procedural layout's vias stated alone keep their drawings, which the
/// parameters' `at` names by path.
#[test]
fn a_procedural_layout_s_vias_alone_keep_their_drawings() {
    let source = Source {
        procedural: true,
        ..Default::default()
    };
    let mut found = vec![finding(
        "clk: via1",
        vec![
            via("landing", "top", "", "first", "clk"),
            via("tail", "top", "", "first/inner", "clk"),
        ],
        vec![],
    )];
    advise(&mut found, &sources("top", source));
    let a = alone(&found[0].edits);
    assert_eq!(a.len(), 1);
    assert!(a[0].procedural);
    assert_eq!(
        a[0].vias
            .iter()
            .map(|v| v.subcell.as_str())
            .collect::<Vec<_>>(),
        ["first", "first/inner"]
    );
}

/// Two placements of one layout are one source: a cut that no via drew at
/// X2 alone states the net whole in the child's layout, which covers the
/// child's via at X1 and X2 both.
#[test]
fn two_placements_of_one_layout_get_one_decision() {
    let mut found = vec![
        finding(
            "clk: via1",
            vec![
                via("t", "half", "X1", "", "g"),
                via("t", "half", "X2", "", "g"),
            ],
            vec![],
        ),
        finding("out2: via1", vec![], vec![unnamed("half", "X2", "", "g")]),
    ];
    advise(&mut found, &sources("half", Source::default()));
    assert!(alone(&found[0].edits).is_empty(), "{:?}", found[0].edits);
    let w = whole(&found[0].edits);
    assert_eq!(
        (w[0].cell.as_str(), w[0].nets.clone()),
        ("half", texts(&["g"]))
    );
    assert_eq!(whole(&found[1].edits), w);
}

/// A statement's via whose net the cell records no cut of, beside a net
/// stated whole and one not, is a conflict, which prescribes nothing of it.
#[test]
fn a_via_of_no_recorded_net_is_a_conflict() {
    let source = Source {
        statements: vec![recorded("", &["clk", "data"], &[("x", None)])],
        ..Default::default()
    };
    let mut found = vec![finding(
        "clk: via1",
        vec![],
        vec![unnamed("top", "", "", "clk")],
    )];
    advise(&mut found, &sources("top", source));
    let w = whole(&found[0].edits);
    assert!(w[0].dropped.is_empty());
    let conflicts: Vec<&Conflict> = found[0]
        .edits
        .iter()
        .filter_map(|e| match e {
            Edit::Conflict(c) => Some(c),
            _ => None,
        })
        .collect();
    assert_eq!(conflicts.len(), 1);
    assert!(conflicts[0].words.contains("`x`"), "{}", conflicts[0].words);
}

/// Two nets of one procedural entry stated whole, each by its own cut that
/// no via drew: both statements give the entry one edit, reckoned against
/// both nets, which takes both out and leaves it no via.
#[test]
fn an_entry_of_two_nets_stated_whole_takes_one_edit() {
    let source = Source {
        procedural: true,
        statements: vec![recorded(
            "",
            &["clk", "data"],
            &[("clk_landing", Some("clk")), ("data_landing", Some("data"))],
        )],
        ..Default::default()
    };
    let mut found = vec![
        finding("clk: via1", vec![], vec![unnamed("top", "", "", "clk")]),
        finding("data: via1", vec![], vec![unnamed("top", "", "", "data")]),
    ];
    advise(&mut found, &sources("top", source));
    let entries: Vec<&EntryEdit> = found
        .iter()
        .flat_map(|f| whole(&f.edits))
        .flat_map(|w| w.entries.iter())
        .collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0], entries[1]);
    assert_eq!(entries[0].remove_nets, ["clk", "data"]);
    assert_eq!(entries[0].remove_at, ["clk_landing", "data_landing"]);
}

/// A via of two findings, which drew single cuts on two layers, is in one
/// edit that states vias alone, which both findings give.
#[test]
fn a_via_of_two_findings_is_stated_alone_once() {
    let source = Source {
        procedural: true,
        ..Default::default()
    };
    let mut found = vec![
        finding(
            "n: via1",
            vec![
                via("other", "top", "", "", "n"),
                via("stack", "top", "", "", "n"),
            ],
            vec![],
        ),
        finding("n: via2", vec![via("stack", "top", "", "", "n")], vec![]),
    ];
    advise(&mut found, &sources("top", source));
    assert_eq!(found[0].edits, found[1].edits);
    let a = alone(&found[0].edits);
    assert_eq!(a.len(), 1);
    assert_eq!(
        a[0].vias
            .iter()
            .map(|v| v.name.as_str())
            .collect::<Vec<_>>(),
        ["other", "stack"]
    );
}

/// A finding whose cuts a statement of their net whole covers gives no
/// edit that states another finding's vias alone, though they share a
/// drawing: `clk: via1`, whose via `t` an unnamed cut of `clk` on via2
/// makes whole, gives that statement alone, and `data: via1` the edit that
/// states `data_landing` alone; in a stick diagram and in a procedural
/// layout.
#[test]
fn a_finding_gives_only_the_edits_of_its_own_cuts() {
    for procedural in [false, true] {
        let source = Source {
            procedural,
            ..Default::default()
        };
        let mut found = vec![
            finding("clk: via1", vec![via("t", "top", "", "", "clk")], vec![]),
            finding("clk: via2", vec![], vec![unnamed("top", "", "", "clk")]),
            finding(
                "data: via1",
                vec![via("data_landing", "top", "", "", "data")],
                vec![],
            ),
        ];
        advise(&mut found, &sources("top", source));
        assert!(
            found[0].edits.iter().all(|e| matches!(e, Edit::Whole(_))),
            "{procedural}: {:?}",
            found[0].edits
        );
        assert_eq!(whole(&found[0].edits)[0].nets, ["clk"]);
        assert_eq!(found[2].edits.len(), 1, "{:?}", found[2].edits);
        let a = alone(&found[2].edits);
        assert_eq!(a[0].vias[0].name, "data_landing");
    }
}
