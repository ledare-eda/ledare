// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' joins that face each other (opposing.rs): which joins
//! pair, and of two rows' drains on small diagrams of the fixtures' block,
//! expanded as expand_tests.rs expands them, what their construction offers
//! by the block's intents and the statements that name its vias.

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::Site;
use placed_rust_proto::ledare::rows::Rows;

use super::super::tests::{closed, expanded_on_edited_facts};
use super::nearest;

#[test]
fn each_join_pairs_with_its_one_nearest_of_the_other_row() {
    // Lower 0 and 1, upper 10 and 11: 0 nearest 10, 1 nearest 11.
    let candidates = [(0, 10, 0), (0, 11, 900), (1, 10, 800), (1, 11, 0)];
    assert_eq!(nearest(&candidates), [(0, 10), (1, 11)]);
}

#[test]
fn a_join_whose_nearest_two_stand_alike_pairs_with_neither() {
    // Upper 10 stands as near lower 0 as lower 1: it pairs with neither, and
    // neither of them with another.
    let candidates = [(0, 10, 300), (1, 10, 300)];
    assert_eq!(nearest(&candidates), []);
    // Where lower 1 has a nearer partner, 11, it takes that one; 10, whose
    // nearest two still stand alike, pairs with neither.
    let candidates = [(0, 10, 300), (1, 10, 300), (1, 11, 100)];
    assert_eq!(nearest(&candidates), [(1, 11)]);
}

#[test]
fn a_pair_needs_each_to_be_the_others_nearest() {
    // Lower 0's nearest is 10, but 10's is lower 1.
    let candidates = [(0, 10, 200), (1, 10, 100), (1, 11, 150)];
    assert_eq!(nearest(&candidates), [(1, 10)]);
}

/// A layout of one frame whose rows are `upper`, the fixtures' M9, over
/// `lower`, its M0, their sources and drains facing the track between
/// them, which holds `wire`, with a column `c` of "tail" to the top edge
/// and a tap rail of "vss" below.
fn drains(wire: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                c := column(\"tail\", to = \"top\", pin = True),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
                t_tail := track({wire}),
                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
"
    )
}

/// The latch's form of a wire of the two rows' drains: a column, then both
/// rows' contacts.
const DRAINS: &str = "wire(\"tail\", c, contacts(upper, \"tail\"), contacts(lower, \"tail\"))";

/// The upper drain's contact and the lower one's, by their names in the
/// placed rows.
const UPPER_D: &str = "upper.tail.sd.1";
const LOWER_D: &str = "lower.tail.sd.1";

/// The drains' construction's name.
const SITE: &str = "t_tail.tail/upper.tail.sd.1-lower.tail.sd.1";

/// `rows` with the drains' contacts' windows' left edges moved, the upper
/// one's to `upper` and the lower one's to `lower`.
fn moved(rows: &mut Rows, upper: i64, lower: i64) {
    for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
        let x0 = match c.name.as_str() {
            UPPER_D => upper,
            LOWER_D => lower,
            _ => continue,
        };
        let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
        let width = rect.x1 - rect.x0;
        rect.x0 = x0;
        rect.x1 = x0 + width;
    }
}

/// DRAINS expanded with the drains 300 nm apart across, the block's facts
/// edited by `facts`.
fn drains_with(facts: impl FnOnce(&mut stick_frontend::Facts)) -> Expanded {
    let (found, _) =
        expanded_on_edited_facts(&drains(DRAINS), |rows| moved(rows, 0, 300), facts).unwrap();
    closed(&found);
    found
}

/// The one site of `expanded`'s graph.
fn site(expanded: &Expanded) -> &Site {
    let sites = &expanded.graph.as_option().unwrap().sites;
    assert_eq!(sites.len(), 1, "{sites:?}");
    &sites[0]
}

/// The names of `site`'s alternatives.
fn offered(site: &Site) -> Vec<&str> {
    site.alternatives.iter().map(|a| a.name.as_str()).collect()
}

/// `facts` with a matched group of `members`, which asks nothing more.
fn grouped(facts: &mut stick_frontend::Facts, members: &[&str]) {
    facts.groups.push(stick_frontend::MatchGroup {
        members: members.iter().map(|m| m.to_string()).collect(),
        equal_metal_coverage: false,
        no_unrelated_conductors: false,
        common_centroid: false,
        equal_second_moments: false,
    });
}

#[test]
fn two_rows_contacts_that_no_intent_excepts_may_join_every_way() {
    // M9's and M0's drains, of no matched group, on "tail", which the block
    // doesn't state resistance-critical: a site on the wire's track, between
    // the column's station and a free right end, offering every way, each
    // access's envelope its own vias.
    let found = drains_with(|_| {});
    let site = site(&found);
    assert_eq!(site.name, SITE);
    assert_eq!(site.family, "opposing_joins_on_track");
    assert_eq!(
        offered(site),
        [
            "aligned",
            "two_vias",
            "reach_upper_right",
            "reach_upper_left",
            "reach_lower_right",
            "reach_lower_left"
        ]
    );
    let two = site
        .alternatives
        .iter()
        .find(|a| a.name == "two_vias")
        .unwrap();
    let envelopes: Vec<(&str, &[String])> = two
        .accesses
        .iter()
        .map(|a| (a.pin.as_str(), &a.envelope[..]))
        .collect();
    let vias = [format!("{SITE}.two_vias.vu"), format!("{SITE}.two_vias.vl")];
    assert_eq!(envelopes, [(UPPER_D, &vias[..]), (LOWER_D, &vias[..])]);
    assert_eq!(
        site.slots,
        [format!("{SITE}.upper_via"), format!("{SITE}.lower_via")]
    );
}

#[test]
fn contacts_on_a_resistance_critical_net_never_reach() {
    // "tail" stated resistance-critical: neither escape turns along the
    // track to the other's via, whatever the contacts' marks.
    let found = drains_with(|facts| {
        facts.resistance_critical.insert("tail".to_string());
    });
    assert_eq!(offered(site(&found)), ["aligned", "two_vias"]);
}

#[test]
fn a_matched_groups_contact_keeps_its_escape_its_own() {
    // M0, the lower drain's device, of a matched group with MB: the lower
    // escape never turns to the upper via, while the upper one may still
    // reach the via at the lower join; and of M9's group, the other way.
    let found = drains_with(|facts| grouped(facts, &["M0", "MB"]));
    assert_eq!(
        offered(site(&found)),
        [
            "aligned",
            "two_vias",
            "reach_lower_right",
            "reach_lower_left"
        ]
    );
    let found = drains_with(|facts| grouped(facts, &["M9", "MB"]));
    assert_eq!(
        offered(site(&found)),
        [
            "aligned",
            "two_vias",
            "reach_upper_right",
            "reach_upper_left"
        ]
    );
    // A group of another net's devices alone excepts nothing of "tail".
    let found = drains_with(|facts| grouped(facts, &["MA", "MB"]));
    assert_eq!(offered(site(&found)).len(), 6);
}

#[test]
fn a_one_sided_cuts_leaves_every_alternative_and_names_its_joins_slot() {
    // Two cuts along x on the upper join alone: a statement names its slot,
    // which leaves out no alternative that binds a via to each slot, and the
    // shared via of one takes it.
    let wire =
        "wire(\"tail\", c, contacts(upper, \"tail\", cuts = \"two_x\"), contacts(lower, \"tail\"))";
    let (found, _) =
        expanded_on_edited_facts(&drains(wire), |rows| moved(rows, 0, 300), |_| {}).unwrap();
    closed(&found);
    assert_eq!(offered(site(&found)).len(), 6);
    let said: Vec<String> = found
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert_eq!(said, [format!("two cuts along x at [{SITE}.upper_via]")]);
}

/// A layout of one frame whose rows are the fixtures' M9 over M0, their
/// drains facing the track `t_tail` between them, which holds a wire of the
/// two drains alone; `other`, a line of `rows` below it, and the layout's
/// statements `statements`, each a line.
fn alone(other: &str, statements: &str) -> String {
    let statements = if statements.is_empty() {
        String::new()
    } else {
        format!("    statements = [\n{statements}    ],\n")
    };
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
                t_tail := track(wire(\"tail\", contacts(upper, \"tail\"), contacts(lower, \"tail\"))),
{other}                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
{statements})
"
    )
}

/// `text` expanded with the drains `apart` nm apart across.
fn alone_apart(text: &str, apart: i64) -> Expanded {
    let (found, _) = expanded_on_edited_facts(text, |rows| moved(rows, 0, apart), |_| {})
        .unwrap_or_else(|said| panic!("{said:?}"));
    closed(&found);
    found
}

/// The labels of `expanded`'s orders that name an item of the drains'
/// wire, `t_tail.tail`, sorted.
fn tail_orders(expanded: &Expanded) -> Vec<String> {
    let mut found: Vec<String> = expanded
        .graph
        .as_option()
        .unwrap()
        .orders
        .iter()
        .filter(|o| o.items.iter().any(|i| i.starts_with("t_tail.tail")))
        .map(|o| o.label.clone())
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The family of the drains' construction: its site's, or of a fallback,
/// by the via that the upper drain lands on, an `ON_TRACK` pair's slot.
fn family(expanded: &Expanded) -> &'static str {
    let graph = expanded.graph.as_option().unwrap();
    if let Some(site) = graph.sites.first() {
        return if site.family == "opposing_joins_on_track" {
            "on_track"
        } else {
            "direct"
        };
    }
    let via = |name: &str| {
        graph.nodes.iter().any(|n| {
            matches!(&n.kind, Some(graph_rust_proto::ledare::routing::node::Kind::Via(v))
                if v.name == name)
        })
    };
    if via(&format!("{SITE}.upper_via")) {
        "on_track"
    } else if via(&format!("{SITE}.vu")) {
        "direct"
    } else {
        "none"
    }
}

#[test]
fn a_wire_of_two_joins_alone_is_the_construction_whole() {
    // Nothing orders the wire or its track but the bands beyond it, which
    // the two joins' escapes stand between: the construction is the whole
    // connection, within the envelope and beyond it.
    for apart in [300, 5000] {
        let found = alone_apart(&alone("", ""), apart);
        assert_eq!(family(&found), "direct", "{apart} nm");
        assert_eq!(tail_orders(&found), Vec::<String>::new(), "{apart} nm");
    }
}

#[test]
fn an_order_of_the_wires_track_keeps_its_run() {
    // Another track of the channel with a wire on m2, which the frame's
    // lines order below the drains' track; and one with a wire on m3, which
    // they don't, and an `above` that names the drains' track and it on
    // m2 or on m1 (the via stacks' lower layer): each keeps the wire's run
    // on its track, whose orders name it — including the pair's via slots
    // on m1 — within the envelope and beyond it, where the pair takes its
    // fallback's two vias on the run.
    let m2 = "                t_vss := track(wire(\"vss\", contacts(upper, \"vss\"))),\n";
    let m3 = "                t_vss := track(wire(\"vss\", contacts(upper, \"vss\"), layer = \"m3\")),\n";
    let stated_m2 = "        above(t_tail, t_vss, layers = [\"m2\"]),\n";
    let stated_m1 = "        above(t_tail, t_vss, layers = [\"m1\"]),\n";
    let cases = [
        (alone(m2, ""), "above(t_tail, t_vss)", None),
        (
            alone(m3, stated_m2),
            "above(t_tail, t_vss, layers = [\"m2\"])",
            Some("m2"),
        ),
        (
            alone(m3, stated_m1),
            "above(t_tail, t_vss, layers = [\"m1\"])",
            Some("m1"),
        ),
    ];
    for (text, order, layer) in &cases {
        for apart in [300, 5000] {
            let found = alone_apart(text, apart);
            assert_eq!(family(&found), "on_track", "{order}, {apart} nm");
            let orders = tail_orders(&found);
            assert!(
                orders.contains(&order.to_string()),
                "{order}, {apart} nm: {orders:?}"
            );
            if *layer == Some("m1") {
                let graph = found.graph.as_option().unwrap();
                for slot in ["upper_via", "lower_via"] {
                    let expected = format!("{SITE}.{slot}");
                    assert!(
                        graph.orders.iter().any(|o| {
                            o.label == *order
                                && o.layers == ["m1"]
                                && o.items.first().is_some_and(|i| i == &expected)
                        }),
                        "{order}, {apart} nm: missing m1 order for {expected} in {:?}",
                        graph.orders
                    );
                }
            }
        }
    }
}

#[test]
fn a_pair_beside_a_pin_on_the_wires_own_metal_keeps_ordinary_vias() {
    // A wire taking two offset transistor joins on m1 and a neighbouring
    // frame's passive terminal on the wire's own metal, m2 (`Pin` stop):
    // `Via.on` cannot name a `Pin`, so when the passive terminal shares a
    // group with the pair, the pair keeps ordinary vias instead of forming a
    // site or fallback landing on the `Pin`. Separating them with a column
    // puts the pair in its own group, where it still opens a site.
    let layout_with = |wire: &str, col: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
{col}                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
                t_vss := track({wire}),
                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(cap),
                right_end(cap),
            ],
            rows = [
                cap := capacitors(\"C1\", contacts = \"left\"),
            ],
        ),
    ],
    align = \"top\",
)
"
        )
    };
    let edit_rows = |rows: &mut Rows| {
        for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
            let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
            let width = rect.x1 - rect.x0;
            match c.name.as_str() {
                "upper.vss.sd.0" => {
                    rect.x0 = 0;
                    rect.x1 = width;
                }
                "lower.vss.sd.0" => {
                    rect.x0 = 300;
                    rect.x1 = 300 + width;
                }
                name if name.starts_with("cap.C1.") => {
                    c.shape.get_or_insert_default().layer = "m2".into();
                }
                _ => {}
            }
        }
    };
    let same_group = layout_with(
        "wire(\"vss\", contacts(upper, \"vss\"), contacts(lower, \"vss\"), contacts(cap, \"vss\"))",
        "",
    );
    let (found, _) = expanded_on_edited_facts(&same_group, edit_rows, |_| {})
        .unwrap_or_else(|said| panic!("{said:?}"));
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert!(
        graph.segments.iter().any(|s| {
            s.layer == "m2" && (s.start.starts_with("cap.C1.") || s.end.starts_with("cap.C1."))
        }),
        "expected cap.C1 Pin stop directly on the m2 run: {:?}",
        graph.segments
    );
    assert!(
        graph.sites.is_empty(),
        "pair sharing a group with a Pin stop must keep ordinary vias: {:?}",
        graph.sites
    );
    assert!(found.constructions.is_empty(), "{:?}", found.constructions);
    for n in &graph.nodes {
        if let Some(graph_rust_proto::ledare::routing::node::Kind::Via(v)) = &n.kind {
            assert!(
                v.on.as_option().is_none(),
                "unexpected Via.on naming a Pin: {v:?}"
            );
        }
    }

    let separated = layout_with(
        "wire(\"vss\", contacts(upper, \"vss\"), contacts(lower, \"vss\"), c, contacts(cap, \"vss\"))",
        "                c := column(\"vss\", to = \"top\"),\n",
    );
    let (found, _) = expanded_on_edited_facts(&separated, edit_rows, |_| {})
        .unwrap_or_else(|said| panic!("{said:?}"));
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert_eq!(graph.sites.len(), 1, "{:?}", graph.sites);
    assert_eq!(graph.sites[0].family, "opposing_joins_on_track");
}
