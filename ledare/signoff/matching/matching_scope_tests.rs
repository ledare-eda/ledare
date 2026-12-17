// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const PDK: &str = "gf180mcuD";

fn drawn(name: &str, fingerprint: &str) -> Option<Drawn> {
    Some(Drawn {
        name: name.to_string(),
        fingerprint: fingerprint.to_string(),
    })
}

fn given(target: &str, cell: Option<Drawn>, children: &[&str]) -> Given {
    let children: Vec<String> = children.iter().map(|c| format!("@@//b:{c}")).collect();
    Given {
        source: format!("{target}.binpb"),
        index: index(&format!("@@//b:{target}"), PDK, cell, &children),
    }
}

fn scope(root: &Given, tested: &[Given]) -> Scope {
    Scope::of(PDK, root, tested).unwrap()
}

fn refused(root: &Given, tested: &[Given]) -> String {
    Scope::of(PDK, root, tested).unwrap_err()
}

fn labels<'a>(targets: impl Iterator<Item = &'a Target>) -> Vec<&'a str> {
    targets.map(|t| t.label.as_str()).collect()
}

#[test]
fn an_index_names_each_child_once_in_order() {
    let children = ["@@//b:z", "@@//b:a", "@@//b:z"].map(String::from);
    let written = index("@@//b:p", PDK, drawn("p", "f0"), &children);
    assert_eq!(written.format, FORMAT);
    assert_eq!(written.children, ["@@//b:a", "@@//b:z"]);
    assert_eq!(written.cell.as_option().unwrap().fingerprint, "f0");
    assert!(index("@@//b:l", PDK, None, &[]).cell.as_option().is_none());
}

#[test]
fn a_layoutless_target_forwards_what_is_below_it() {
    // P -> L -> G, L without a layout: G is below P, but no child of it.
    let g = given("g", drawn("g", "fg"), &[]);
    let l = given("l", None, &["g"]);
    let p = given("p", drawn("p", "fp"), &["l"]);
    let found = scope(&p, &[g, l]);
    assert_eq!(found.root().label, "@@//b:p");
    assert_eq!(labels(found.children(found.root())), ["@@//b:l"]);
    assert_eq!(labels(found.below()), ["@@//b:l", "@@//b:g"]);
    let fingerprints: Vec<&str> = (found.below())
        .filter_map(|t| t.cell.as_ref())
        .map(|c| c.fingerprint.as_str())
        .collect();
    assert_eq!(fingerprints, ["fg"]);
    let l = found.target("@@//b:l").unwrap();
    assert_eq!(labels(found.children(l)), ["@@//b:g"]);
    assert!(found.target("@@//b:x").is_none());
}

#[test]
fn a_direct_edge_changes_the_root_s_coverage_alone() {
    // P -> H -> G, and then P -> G beside it, of the same files below P.
    let g = given("g", drawn("g", "fg"), &[]);
    let h = given("h", drawn("h", "fh"), &["g"]);
    let tested = [g, h];
    let one = scope(&given("p", drawn("p", "fp"), &["h"]), &tested);
    let two = scope(&given("p", drawn("p", "fp"), &["g", "h"]), &tested);
    assert_ne!(one.coverage("@@//b:p"), two.coverage("@@//b:p"));
    for below in ["@@//b:h", "@@//b:g"] {
        assert_eq!(one.coverage(below), two.coverage(below), "{below}");
    }
    assert_eq!(labels(two.below()), ["@@//b:g", "@@//b:h"]);
    assert_eq!(labels(two.children(two.root())), ["@@//b:g", "@@//b:h"]);
}

#[test]
fn a_coverage_changes_with_what_is_below_it() {
    let p = given("p", drawn("p", "fp"), &["h"]);
    let h = given("h", drawn("h", "fh"), &["g"]);
    let before = scope(&p, &[h.clone(), given("g", drawn("g", "fg"), &[])]);
    let after = scope(&p, &[h, given("g", drawn("g", "fg2"), &[])]);
    for label in ["@@//b:p", "@@//b:h", "@@//b:g"] {
        assert_ne!(before.coverage(label), after.coverage(label), "{label}");
    }
    // A layout dropped is a change too.
    let layoutless = scope(
        &given("p", drawn("p", "fp"), &["h"]),
        &[given("h", None, &["g"]), given("g", drawn("g", "fg"), &[])],
    );
    assert_ne!(before.coverage("@@//b:h"), layoutless.coverage("@@//b:h"));
}

#[test]
fn two_targets_that_draw_alike_stay_two() {
    let a = given("a", drawn("cell", "f"), &[]);
    let b = given("b", drawn("cell", "f"), &[]);
    let found = scope(&given("p", None, &["a", "b"]), &[a, b]);
    assert_ne!(found.coverage("@@//b:a"), found.coverage("@@//b:b"));
    assert_eq!(labels(found.below()), ["@@//b:a", "@@//b:b"]);
}

#[test]
fn a_coverage_is_pinned() {
    // The digest that evidence will be bound to: an edit of its bytes is a
    // new FORMAT.
    let found = scope(&given("g", drawn("g", "fg"), &[]), &[]);
    assert_eq!(
        found.coverage("@@//b:g").unwrap(),
        "ac1f75e70f91d32f50e78ccacb9466c173c410a73820f073d72a03789e6bacb5"
    );
}

#[test]
fn an_equivalence_is_of_what_is_drawn_through_drawn_children() {
    // Two targets that draw alike, each with a child that draws alike:
    // equivalent, though their labels and coverages differ.
    let a = given("a", drawn("cell", "f"), &["g"]);
    let b = given("b", drawn("cell", "f"), &["g2"]);
    let g = given("g", drawn("leaf", "fl"), &[]);
    let g2 = given("g2", drawn("leaf", "fl"), &[]);
    // A third draws alike, its child without a layout between: what its
    // own report takes for its children's differs.
    let c = given("c", drawn("cell", "f"), &["l"]);
    let l = given("l", None, &["g"]);
    // A fourth draws alike with no child at all, as the third's children
    // count for nothing.
    let d = given("d", drawn("cell", "f"), &[]);
    let found = scope(
        &given("p", drawn("p", "fp"), &["a", "b", "c", "d"]),
        &[a, b, c, d, g, g2, l],
    );
    let alike = |x: &str, y: &str| {
        found.equivalence(&format!("@@//b:{x}")) == found.equivalence(&format!("@@//b:{y}"))
    };
    assert_ne!(found.coverage("@@//b:a"), found.coverage("@@//b:b"));
    assert!(alike("a", "b"));
    assert!(alike("g", "g2"));
    assert!(!alike("a", "c"));
    assert!(alike("c", "d"));
    assert!(!alike("a", "d"));
    assert!(found.equivalence("@@//b:x").is_none());
    // Another drawing below makes them differ.
    let other = scope(
        &given("p", drawn("p", "fp"), &["a", "b"]),
        &[
            given("a", drawn("cell", "f"), &["g"]),
            given("b", drawn("cell", "f"), &["g2"]),
            given("g", drawn("leaf", "fl"), &[]),
            given("g2", drawn("leaf", "fl2"), &[]),
        ],
    );
    assert_ne!(other.equivalence("@@//b:a"), other.equivalence("@@//b:b"));
}

#[test]
fn indices_that_the_root_doesn_t_reach_are_left_out() {
    let found = scope(&given("p", None, &[]), &[given("x", drawn("x", "fx"), &[])]);
    assert_eq!(labels(found.below()), Vec::<&str>::new());
    assert!(found.target("@@//b:x").is_none());
}

#[test]
fn an_index_given_twice_alike_is_one() {
    let g = given("g", drawn("g", "fg"), &[]);
    let p = given("p", drawn("p", "fp"), &["g"]);
    let found = scope(&p, &[g.clone(), g, p.clone()]);
    assert_eq!(labels(found.below()), ["@@//b:g"]);
}

#[test]
fn what_isn_t_an_index_is_refused() {
    let p = given("p", None, &[]);
    let mut report = p.clone();
    report.index.format = 0;
    assert_eq!(
        refused(&report, &[]),
        "p.binpb is no matching index of format 1: its format is 0"
    );
    let mut unnamed = p.clone();
    unnamed.index.target = String::new();
    assert_eq!(
        refused(&unnamed, &[]),
        "p.binpb is a matching index of no target"
    );
    let mut elsewhere = p.clone();
    elsewhere.index.pdk = "sky130A".to_string();
    assert_eq!(
        refused(&p, &[elsewhere]),
        "p.binpb is @@//b:p's matching index on sky130A, not on gf180mcuD"
    );
    let mut nameless = given("p", drawn("p", "fp"), &[]);
    nameless.index.cell.as_option_mut().unwrap().fingerprint = String::new();
    assert_eq!(
        refused(&nameless, &[]),
        "p.binpb gives @@//b:p's cell without its name or its fingerprint"
    );
    let listed = "p.binpb lists @@//b:p's children other than by their labels, each once, \
                  sorted, and none its own";
    for children in [
        vec!["@@//b:z", "@@//b:a"],
        vec!["@@//b:a", "@@//b:a"],
        vec![""],
        vec!["@@//b:p"],
    ] {
        let mut wrong = p.clone();
        wrong.index.children = children.iter().map(|c| c.to_string()).collect();
        assert_eq!(refused(&wrong, &[]), listed, "{children:?}");
    }
}

#[test]
fn a_graph_that_isn_t_whole_is_refused() {
    let p = given("p", drawn("p", "fp"), &["h"]);
    assert_eq!(
        refused(&p, &[given("h", drawn("h", "fh"), &["g"])]),
        "@@//b:h has the child @@//b:g, of which no matching index is given"
    );
    let mut other = given("h", drawn("h", "fh2"), &[]);
    other.source = "elsewhere/h.binpb".to_string();
    assert_eq!(
        refused(&p, &[given("h", drawn("h", "fh"), &[]), other]),
        "h.binpb and elsewhere/h.binpb are two matching indices of @@//b:h that disagree"
    );
    assert_eq!(
        refused(&p, &[given("h", drawn("h", "fh"), &["p"])]),
        "@@//b:p is below itself in the matching indices"
    );
    assert_eq!(
        refused(&p, &[given("h", None, &["g"]), given("g", None, &["h"])]),
        "@@//b:h is below itself in the matching indices"
    );
}
