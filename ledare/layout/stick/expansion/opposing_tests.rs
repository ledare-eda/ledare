// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' joins that face each other (opposing.rs): which joins
//! pair, and of two rows' drains on small diagrams of the fixtures' block,
//! expanded as expand_fixtures.rs expands them, what their construction offers
//! by the block's intents and the statements that name its vias.

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::Site;
use placed_rust_proto::ledare::rows::Rows;

use super::super::fixtures::{closed, expanded_on_edited_facts};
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
                c := column(\"tail\", to = \"top\"),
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

/// A layout of one frame whose rows are the fixtures' M9 over M0, their
/// sources and drains facing the tracks `tracks` between them, each a line
/// of `rows`, the frame's columns `columns` between its ends.
fn facing(columns: &str, tracks: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
{columns}                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
{tracks}                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
"
    )
}

/// The track `t_tail` of the wire `wire`.
fn track(wire: &str) -> String {
    format!("                t_tail := track({wire}),\n")
}

/// The column of "tail" to the top edge, which keeps the drains' wire's run.
const COLUMN: &str = "                c := column(\"tail\", to = \"top\"),\n";

/// A track of "vss" whose wire takes M9's source, which escapes down into
/// the gap that the drains' escapes cross, on `layer`.
fn vss_track(layer: &str) -> String {
    format!(
        "                t_vss := track(wire(\"vss\", contacts(upper, \"vss\"), layer = \"{layer}\")),\n"
    )
}

/// `rows` with the contact named `name`'s window across set to `x0` and
/// `width`, its own width where `None`.
fn set_window(rows: &mut Rows, name: &str, x0: i64, width: Option<i64>) {
    for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
        if c.name != name {
            continue;
        }
        let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
        let width = width.unwrap_or(rect.x1 - rect.x0);
        rect.x0 = x0;
        rect.x1 = x0 + width;
    }
}

/// M9's source, of "vss", the drains' neighbour in its row.
const SOURCE: &str = "upper.vss.sd.2";

/// `text` expanded with the drains' windows across at `upper` and
/// `lower`, each its left edge and its width, and M9's source's left edge
/// at `source`.
fn aligned_at(text: &str, upper: (i64, i64), lower: (i64, i64), source: i64) -> Expanded {
    let edit = |rows: &mut Rows| {
        set_window(rows, UPPER_D, upper.0, Some(upper.1));
        set_window(rows, LOWER_D, lower.0, Some(lower.1));
        set_window(rows, SOURCE, source, None);
    };
    let (found, _) =
        expanded_on_edited_facts(text, edit, |_| {}).unwrap_or_else(|said| panic!("{said:?}"));
    closed(&found);
    found
}

/// Whether `expanded`'s graph holds a via named `name`.
fn has_via(expanded: &Expanded, name: &str) -> bool {
    expanded.graph.as_option().unwrap().nodes.iter().any(|n| {
        matches!(&n.kind, Some(graph_rust_proto::ledare::routing::node::Kind::Via(v))
            if v.name == name)
    })
}

/// The sites of `expanded`'s graph, by name and family.
fn sites(expanded: &Expanded) -> Vec<(&str, &str)> {
    let graph = expanded.graph.as_option().unwrap();
    graph
        .sites
        .iter()
        .map(|s| (s.name.as_str(), s.family.as_str()))
        .collect()
}

/// M9's source as near the drains as twice metal 1's least width and space
/// (920 nm on gf180mcuD), and far from them.
const NEAR: i64 = 600;
const FAR: i64 = 20000;

/// A contact's window as placed on gf180mcuD, as wide as an escape, so
/// that two of them stand aligned only where they stand alike; and twice
/// as wide, which one via spans 100 nm off.
const ONE: (i64, i64) = (0, 230);
const WIDE: (i64, i64) = (0, 460);
const WIDE_OFF: (i64, i64) = (100, 460);

/// The drains' shared via, which the upper one's escape makes.
const SHARED: &str = "t_tail.tail/upper.tail.sd.1.via";

#[test]
fn an_uncrowded_aligned_pair_or_one_of_one_window_keeps_one_plain_via() {
    // The drains' windows 100 nm apart across, which one via spans, with
    // M9's source, of "vss", far from them; and of one window, with the
    // source beside them: one plain via that both share, no site.
    let text = facing(COLUMN, &format!("{}{}", track(DRAINS), vss_track("m2")));
    for (upper, lower, source) in [(WIDE, WIDE_OFF, FAR), (ONE, ONE, NEAR), (WIDE, WIDE, NEAR)] {
        let found = aligned_at(&text, upper, lower, source);
        let label = format!("{upper:?} {lower:?} {source}");
        assert_eq!(sites(&found), [], "{label}");
        assert!(
            found.constructions.is_empty(),
            "{label}: {:?}",
            found.constructions
        );
        assert!(has_via(&found, SHARED), "{label}");
    }
}

#[test]
fn a_crowded_aligned_pair_whose_windows_differ_opens_on_its_track() {
    // The drains' windows 100 nm apart across and M9's source of "vss",
    // escaping down into their gap, 140 nm right of where they overlap: a
    // site on the wire's track, which offers every way, the aligned one
    // too, so that the lowering may set either via outside the overlap.
    let text = facing(COLUMN, &format!("{}{}", track(DRAINS), vss_track("m2")));
    let found = aligned_at(&text, WIDE, WIDE_OFF, NEAR);
    assert_eq!(sites(&found), [(SITE, "opposing_joins_on_track")]);
    assert_eq!(offered(site(&found)).len(), 6);
    assert!(!has_via(&found, SHARED));
}

#[test]
fn aligned_joins_whose_cuts_differ_open_with_a_via_each() {
    // The drains of one window, their joins' `cuts` two ways, which one via
    // can't be (the shared via's statements refused it): a site whose
    // slots each take their join's cuts, binding two vias, so that it
    // offers a via each alone.
    let wire = "wire(\"tail\", c, contacts(upper, \"tail\", cuts = \"two_x\"), \
                contacts(lower, \"tail\", cuts = \"two_y\"))";
    let found = aligned_at(&facing(COLUMN, &track(wire)), ONE, ONE, FAR);
    assert_eq!(sites(&found), [(SITE, "opposing_joins_on_track")]);
    assert_eq!(offered(site(&found)), ["two_vias"]);
    let said: Vec<String> = found
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert_eq!(
        said,
        [
            format!("two cuts along x at [{SITE}.upper_via]"),
            format!("two cuts along y at [{SITE}.lower_via]")
        ]
    );
}

#[test]
fn a_crowded_wire_of_two_aligned_joins_alone_opens_whole() {
    // A wire of the drains alone, of one window, and M9's source on a
    // track whose wire is on metal 3, which orders nothing of metal 2's:
    // beside them, the construction whole, which may join them on metal 1
    // with no via; far from them, one plain via.
    let wire = "wire(\"tail\", contacts(upper, \"tail\"), contacts(lower, \"tail\"))";
    let text = facing("", &format!("{}{}", track(wire), vss_track("m3")));
    let found = aligned_at(&text, ONE, ONE, NEAR);
    assert_eq!(sites(&found), [(SITE, "opposing_joins_direct")]);
    assert!(offered(site(&found)).contains(&"aligned_m1"));
    let found = aligned_at(&text, ONE, ONE, FAR);
    assert_eq!(sites(&found), []);
    assert!(has_via(&found, SHARED));
}

#[test]
fn several_joins_aligned_with_one_keep_its_plain_via() {
    // M0's two sources of "vss" both under M9's one, each of whose windows
    // one via spans with M9's, the one 100 nm off across, and M9's drain of
    // "tail" escaping down beside them: no pair of one to one, so both
    // share the upper source's via, as before; with M0's other source far
    // off, the first and M9's pair, and open.
    let tracks = "                t_vss := track(wire(\"vss\", c, contacts(upper, \"vss\"), \
                  contacts(lower, \"vss\"))),\n                \
                  t_tail := track(wire(\"tail\", contacts(upper, \"tail\"), layer = \"m3\")),\n";
    let text = facing(
        "                c := column(\"vss\", to = \"top\"),\n",
        tracks,
    );
    let expand = |other: (i64, i64)| {
        let edit = |rows: &mut Rows| {
            set_window(rows, SOURCE, WIDE.0, Some(WIDE.1));
            set_window(rows, "lower.vss.sd.2", WIDE_OFF.0, Some(WIDE_OFF.1));
            set_window(rows, "lower.vss.sd.3", other.0, Some(other.1));
            set_window(rows, UPPER_D, NEAR, None);
        };
        let (found, _) =
            expanded_on_edited_facts(&text, edit, |_| {}).unwrap_or_else(|said| panic!("{said:?}"));
        closed(&found);
        found
    };
    let found = expand(WIDE);
    assert_eq!(sites(&found), []);
    let via = "t_vss.vss/upper.vss.sd.2.via";
    assert!(has_via(&found, via));
    let mut escapes: Vec<&str> = found
        .graph
        .as_option()
        .unwrap()
        .segments
        .iter()
        .filter(|s| s.end == via && s.layer == "m1")
        .map(|s| s.start.as_str())
        .collect();
    escapes.sort_unstable();
    assert_eq!(escapes, ["lower.vss.sd.2", "lower.vss.sd.3", SOURCE]);
    let found = expand((FAR, 230));
    assert_eq!(
        sites(&found),
        [(
            "t_vss.vss/upper.vss.sd.2-lower.vss.sd.2",
            "opposing_joins_on_track"
        )]
    );
}

/// A layout of the fixtures' loads over their pair, M3 | M4 over M1 | M2,
/// their drains, of one window each, facing a track of a wire of each
/// half's two alone, each the other's image under `mirror_x`, and a track
/// of the loads' sources of "vdd" on metal 3, which escape down into the
/// drains' gap, each 790 nm from the drain beside it.
const HALVES: &str = "layout(
    frames = [
        frame(
            columns = [
                left_end(roof, load, pair, ground),
                right_end(roof, load, pair, ground),
            ],
            rows = [
                roof := rail(\"vdd\"),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_vdd := track(wire(\"vdd\", contacts(load, \"vdd\"), layer = \"m3\")),
                t_out := track(
                    wire(\"outn\", contacts(left(load), \"outn\"), contacts(left(pair), \"outn\")),
                    wire(\"outp\", contacts(right(load), \"outp\"), contacts(right(pair), \"outp\")),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
            symmetry = [mirror_x(nets = {\"outp\": \"outn\"})],
        ),
    ],
)
";

/// HALVES expanded with the loads' sources `moved` far right of the rows:
/// the outer one left of the axis, the one on it and the outer one right
/// of it.
fn halves_moved(moved: &[&str]) -> Expanded {
    let edit = |rows: &mut Rows| {
        for (i, name) in moved.iter().enumerate() {
            set_window(rows, name, FAR + 2000 * i as i64, None);
        }
    };
    let (found, _) =
        expanded_on_edited_facts(HALVES, edit, |_| {}).unwrap_or_else(|said| panic!("{said:?}"));
    closed(&found);
    found
}

#[test]
fn a_mirror_x_opens_an_aligned_pair_with_its_crowded_image() {
    // The loads' sources beside the left drains alone, the one on the axis
    // and the right one moved 20 um out: the left pair is crowded, its
    // image isn't, and the `mirror_x` opens both, each the other's image,
    // so that no site pairs with a plain via, which a direct construction's
    // fallback couldn't; and so with the right one crowded alone. With
    // every source moved out, both keep a plain via.
    let left = "t_out.outn/load.outn.sd.1-pair.outn.sd.2";
    let right = "t_out.outp/load.outp.sd.2-pair.outp.sd.3";
    let direct = "opposing_joins_direct";
    for moved in [
        ["load.vdd.sd.4", "load.vdd.sd.5"],
        ["load.vdd.sd.4", "load.vdd.sd.3"],
    ] {
        let found = halves_moved(&moved);
        assert_eq!(
            sites(&found),
            [(left, direct), (right, direct)],
            "{moved:?}"
        );
        for site in &found.graph.as_option().unwrap().sites {
            let peer = if site.name == left { right } else { left };
            let peers: Vec<&str> = site.images.iter().map(|i| i.site.as_str()).collect();
            assert_eq!(peers, [peer], "{moved:?}: {}", site.name);
        }
    }
    let found = halves_moved(&["load.vdd.sd.3", "load.vdd.sd.4", "load.vdd.sd.5"]);
    assert_eq!(sites(&found), []);
}

#[test]
fn aligned_joins_no_end_pads_respects_effective_stack_layers() {
    let layout_with = |label_l: bool, stmts: &str| {
        let lower_join = if label_l {
            "l := contacts(lower, \"tail\")"
        } else {
            "contacts(lower, \"tail\")"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                c := column(\"tail\", to = \"top\"),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
                t_tail := track(wire(\"tail\", c, u := contacts(upper, \"tail\"), {lower_join})),
                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    statements = [{stmts}],
)
"
        )
    };
    // Out-of-stack release on an m1-m2 pair (layers = ["m3"]) has no effect on
    // the shared via: keep one plain via rather than opening a two-via site
    // that cannot fit on identical one-escape-wide windows.
    let out_of_stack = layout_with(
        false,
        "no_end_pads(layers = [\"m3\"], at = [u], why = \"above stack\")",
    );
    let found = aligned_at(&out_of_stack, ONE, ONE, FAR);
    assert_eq!(sites(&found), []);
    assert!(has_via(&found, SHARED));

    // Same effective stack layers (empty layers vs explicit ["m1", "m2"]) also
    // keep one plain shared via.
    let same_effective = layout_with(
        true,
        "no_end_pads(at = [u], why = \"all\"), \
         no_end_pads(layers = [\"m1\", \"m2\"], at = [l], why = \"stack\")",
    );
    let found = aligned_at(&same_effective, ONE, ONE, FAR);
    assert_eq!(sites(&found), []);
    assert!(has_via(&found, SHARED));

    // Different in-stack layer scopes on the two joins open a site with
    // vias_distinct (offering two_vias alone).
    for (label_l, stmts) in [
        (
            true,
            "no_end_pads(layers = [\"m1\"], at = [u], why = \"m1\"), \
             no_end_pads(layers = [\"m2\"], at = [l], why = \"m2\")",
        ),
        (
            false,
            "no_end_pads(layers = [\"m1\"], at = [u], why = \"m1\")",
        ),
    ] {
        let found = aligned_at(&layout_with(label_l, stmts), ONE, ONE, FAR);
        assert_eq!(
            sites(&found),
            [(SITE, "opposing_joins_on_track")],
            "{stmts}"
        );
        assert_eq!(offered(site(&found)), ["two_vias"], "{stmts}");
    }

    // On an already-open offset site, an out-of-stack release does not set
    // vias_distinct, so single-via alternatives remain offered.
    let found = aligned_at(&out_of_stack, (0, 230), (300, 230), FAR);
    assert_eq!(sites(&found), [(SITE, "opposing_joins_on_track")]);
    assert!(offered(site(&found)).len() > 1);
}

#[test]
fn aligned_axis_contact_checks_both_half_occurrences() {
    // M1 | M2 places pair.tail.sd.5 on the mirror axis, so both left(pair)
    // and right(pair) take it; the second authored join lands in `twice`.
    // Statements on that second occurrence still govern Trigger A regardless
    // of which half is written first.
    let axis_layout = |wire: &str, stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, tail, ground),
                right_end(pair, tail, ground),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"down\"),
                t_tail := track({wire}),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    statements = [{stmts}],
)
"
        )
    };
    let axis_site = "t_tail.tail/pair.tail.sd.5-tail.tail.sd.1";
    for (wire, two_x) in [
        (
            "wire(\"tail\", contacts(left(pair), \"tail\"), \
             contacts(right(pair), \"tail\", cuts = \"two_x\"), \
             contacts(tail, \"tail\", cuts = \"two_y\"))",
            format!("two cuts along x at [{axis_site}.upper_via, t_tail.tail/pair.tail.sd.6.via]"),
        ),
        (
            "wire(\"tail\", contacts(right(pair), \"tail\"), \
             contacts(left(pair), \"tail\", cuts = \"two_x\"), \
             contacts(tail, \"tail\", cuts = \"two_y\"))",
            format!("two cuts along x at [t_tail.tail/pair.tail.sd.4.via, {axis_site}.upper_via]"),
        ),
    ] {
        let (found, _) = expanded_on_edited_facts(&axis_layout(wire, ""), |_| {}, |_| {})
            .unwrap_or_else(|said| panic!("{wire}: {said:?}"));
        closed(&found);
        assert_eq!(
            sites(&found),
            [(axis_site, "opposing_joins_on_track")],
            "{wire}"
        );
        assert_eq!(offered(site(&found)), ["two_vias"], "{wire}");
        let said: Vec<String> = found
            .statements
            .iter()
            .map(expanded_text::statement_text)
            .collect();
        assert_eq!(
            said,
            [
                two_x,
                format!("two cuts along y at [{axis_site}.lower_via]"),
            ],
            "{wire}"
        );
    }

    // Same for no_end_pads naming only the second half occurrence of the axis
    // contact.
    let wire = "wire(\"tail\", contacts(left(pair), \"tail\"), \
                second := contacts(right(pair), \"tail\"), \
                contacts(tail, \"tail\"))";
    let (found, _) = expanded_on_edited_facts(
        &axis_layout(
            wire,
            "no_end_pads(layers = [\"m2\"], at = [second], why = \"right half\")",
        ),
        |_| {},
        |_| {},
    )
    .unwrap_or_else(|said| panic!("{said:?}"));
    closed(&found);
    assert_eq!(sites(&found), [(axis_site, "opposing_joins_on_track")]);
    assert_eq!(offered(site(&found)), ["two_vias"]);
}

#[test]
fn a_promoted_aligned_orbit_that_cannot_open_demotes_to_plain_vias() {
    // Left pair is crowded (opens as DIRECT); right wire has an explicit
    // `above` statement naming it, so once mirror_x promotes the right pair it
    // opens as ON_TRACK. That family mismatch marks the orbit unopenable and
    // demotes both back to plain shared vias with no error.
    let text = HALVES
        .replace(
            "wire(\"outp\", contacts(right(load), \"outp\")",
            "w_outp := wire(\"outp\", contacts(right(load), \"outp\")",
        )
        .replace(
            "    ],\n)\n",
            "    ],\n    statements = [above(t_vdd, w_outp, layers = [\"m2\"])],\n)\n",
        );
    let edit = |rows: &mut Rows| {
        for (i, name) in ["load.vdd.sd.4", "load.vdd.sd.5"].iter().enumerate() {
            set_window(rows, name, FAR + 2000 * i as i64, None);
        }
    };
    let (found, _) =
        expanded_on_edited_facts(&text, edit, |_| {}).unwrap_or_else(|said| panic!("{said:?}"));
    closed(&found);
    assert_eq!(sites(&found), []);
    let left_via = "t_out.outn/load.outn.sd.1.via";
    let right_via = "w_outp/load.outp.sd.2.via";
    assert!(has_via(&found, left_via));
    assert!(has_via(&found, right_via));
    let paired = found
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .flat_map(|c| c.pairs.iter())
        .any(|p| {
            (p.first == left_via && p.second == right_via)
                || (p.first == right_via && p.second == left_via)
        });
    assert!(paired, "mirror_x must pair the demoted plain shared vias");
}

#[test]
fn bracketed_opposing_pair_alone_reuses_free_ends_with_no_extra_junctions() {
    // [contacts(upper, "tail"), contacts(lower, "tail"), c] at 300 nm offset:
    // opens an opposing_joins_on_track site; the column landing reuses the
    // run's free left/right junctions with zero extra anchor junctions and
    // keeps both overhang flags for m2 minimum area.
    let wire = "wire(\"tail\", [contacts(upper, \"tail\"), contacts(lower, \"tail\"), c])";
    let (found, _) =
        expanded_on_edited_facts(&drains(wire), |rows| moved(rows, 0, 300), |_| {}).unwrap();
    closed(&found);
    assert_eq!(sites(&found), [(SITE, "opposing_joins_on_track")]);
    let graph = found.graph.as_option().unwrap();
    // No `.anchor` junctions: the column landing reuses the run's free ends.
    assert!(
        !graph.nodes.iter().any(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Junction(j)) => {
                j.name.ends_with(".anchor")
            }
            _ => false,
        }),
        "expected no extra anchor junctions: {:?}",
        graph.nodes
    );
    let col = graph
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Via(v)) if v.name == "c@t_tail" => {
                Some(v)
            }
            _ => None,
        })
        .expect("column landing");
    let on = col.on.as_option().expect("column landing on track");
    assert_eq!(
        (on.first.as_str(), on.second.as_str()),
        ("t_tail.tail.left", "t_tail.tail.right")
    );
    let run_seg = graph
        .segments
        .iter()
        .find(|s| s.start == "t_tail.tail.left" && s.end == "t_tail.tail.right")
        .expect("free-end run segment");
    assert!(run_seg.start_overhang && run_seg.end_overhang);
}

#[test]
fn interior_bracketed_opposing_pair_creates_anchor_junctions() {
    // An interior bracket between two fixed columns: the column inside the
    // brackets lands between interior anchor junctions pinned to the two
    // paired pins, while the site lands on the same straight run between the
    // outer columns.
    let text = "layout(
    frames = [
        frame(
            columns = [
                c_left := column(\"tail\", to = \"top\"),
                left_end(upper, lower, ground),
                c := column(\"tail\", to = \"top\"),
                right_end(upper, lower, ground),
                c_right := column(\"tail\", to = \"top\"),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
                t_tail := track(
                    wire(
                        \"tail\",
                        c_left,
                        [contacts(upper, \"tail\"), contacts(lower, \"tail\"), c],
                        c_right,
                    ),
                ),
                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
";
    let (found, _) = expanded_on_edited_facts(text, |rows| moved(rows, 0, 300), |_| {}).unwrap();
    closed(&found);
    assert_eq!(sites(&found), [(SITE, "opposing_joins_on_track")]);
    let graph = found.graph.as_option().unwrap();
    let a_upper = format!("t_tail.tail/{UPPER_D}.anchor");
    let a_lower = format!("t_tail.tail/{LOWER_D}.anchor");
    let col = graph
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Via(v)) if v.name == "c@t_tail" => {
                Some(v)
            }
            _ => None,
        })
        .expect("column landing");
    let on = col.on.as_option().expect("column landing on track");
    assert_eq!(
        (on.first.as_str(), on.second.as_str()),
        (a_upper.as_str(), a_lower.as_str())
    );
    // Both anchor junctions are held at their pins with distance 0.
    for (anchor, pin) in [(&a_upper, UPPER_D), (&a_lower, LOWER_D)] {
        assert!(
            graph
                .distances
                .iter()
                .any(|d| d.first == *anchor && d.second == pin && d.most == 0),
            "missing anchor distance for {anchor} -> {pin}"
        );
    }
    // Stops form one straight run: c_left -> a_upper -> a_lower -> c_right.
    let wire_stops = &found.frames[0].tracks[0].wires[0].stops;
    assert_eq!(
        wire_stops,
        &[
            "c_left@t_tail".to_string(),
            a_upper,
            a_lower,
            "c_right@t_tail".to_string(),
        ]
    );
}

#[test]
fn multi_column_bracket_shares_anchors_and_supports_pin_between() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                c := column(\"tail\", to = \"top\"),
                c2 := column(\"tail\", to = \"top\"),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
                t_tail := track(
                    w_tail := wire(
                        \"tail\",
                        [contacts(upper, \"tail\"), contacts(lower, \"tail\"), c, c2],
                    ),
                ),
                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"tail\", between_joins(w_tail, c, c2)),
        ],
    ),
)
";
    let (found, _) = expanded_on_edited_facts(text, |rows| moved(rows, 0, 300), |_| {}).unwrap();
    closed(&found);
    assert_eq!(
        sites(&found),
        [(
            "w_tail/upper.tail.sd.1-lower.tail.sd.1",
            "opposing_joins_on_track"
        )]
    );
    let graph = found.graph.as_option().unwrap();
    for name in ["c@t_tail", "c2@t_tail"] {
        let col = graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(graph_rust_proto::ledare::routing::node::Kind::Via(v)) if v.name == name => {
                    Some(v)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {name}"));
        let on = col.on.as_option().expect("column landing on track");
        assert_eq!(
            (on.first.as_str(), on.second.as_str()),
            ("w_tail.left", "w_tail.right")
        );
    }
    assert!(
        graph
            .exports
            .iter()
            .any(|e| e.net == "tail" && e.segment == "w_tail/left-right"),
        "expected between_joins(w_tail, c, c2) export: {:?}",
        graph.exports
    );
}

#[test]
fn cross_bracket_aligned_and_distant_bracketed_pairs_stay_plain() {
    // Cross-bracket: column in brackets with upper join only -> stays plain vias.
    let cross = "wire(\"tail\", [contacts(upper, \"tail\"), c], contacts(lower, \"tail\"))";
    let (found, _) =
        expanded_on_edited_facts(&drains(cross), |rows| moved(rows, 0, 300), |_| {}).unwrap();
    closed(&found);
    assert_eq!(sites(&found), []);
    assert!(has_via(&found, &format!("t_tail.tail/{UPPER_D}.via")));
    assert!(has_via(&found, &format!("t_tail.tail/{LOWER_D}.via")));

    // Aligned inside brackets (0 nm): shares one plain via, not promoted.
    let same = "wire(\"tail\", [contacts(upper, \"tail\"), contacts(lower, \"tail\"), c])";
    let (found, _) =
        expanded_on_edited_facts(&drains(same), |rows| moved(rows, 0, 0), |_| {}).unwrap();
    closed(&found);
    assert_eq!(sites(&found), []);
    assert!(has_via(&found, &format!("t_tail.tail/{UPPER_D}.via")));
    assert!(!has_via(&found, &format!("t_tail.tail/{LOWER_D}.via")));

    // Distant inside brackets (4000 nm > 6 * m1 pitch): stays plain vias, no
    // fallback site or anchor junctions.
    let (found, _) =
        expanded_on_edited_facts(&drains(same), |rows| moved(rows, 0, 4000), |_| {}).unwrap();
    closed(&found);
    assert_eq!(sites(&found), []);
    assert!(has_via(&found, &format!("t_tail.tail/{UPPER_D}.via")));
    assert!(has_via(&found, &format!("t_tail.tail/{LOWER_D}.via")));
}

#[test]
fn bracket_straddling_and_split_axis_occurrences_stay_plain() {
    // 1. A bracketed pair straddling an outside join of the same group stays
    // plain so `brackets::stand` never collapses a landing onto one junction.
    // `left(pair)` (x <= 0) holds two tail contacts: outer `pair.tail.sd.4`
    // (at -300 nm, written before the bracket) and inner `pair.tail.sd.5`
    // (at -150 nm, inside the bracket with `tail.tail.sd.1` at -450 nm).
    // `sd.4` stands strictly between `tail` (-450) and `sd.5` (-150), so
    // `brackets::stand` keeps only `sd.5` eligible and `c` lands on `sd.5`'s
    // plain via.
    let straddle = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, tail, ground),
                c := column(\"tail\", to = \"top\"),
                right_end(pair, tail, ground),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"down\"),
                t_tail := track(
                    wire(
                        \"tail\",
                        outer(contacts(left(pair), \"tail\")),
                        [
                            inner(contacts(left(pair), \"tail\"), -1),
                            contacts(tail, \"tail\"),
                            c,
                        ],
                    ),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
";
    let (found, _) = expanded_on_edited_facts(
        straddle,
        |rows| {
            set_window(rows, "pair.tail.sd.4", -300, None);
            set_window(rows, "pair.tail.sd.5", -150, None);
            set_window(rows, "tail.tail.sd.1", -450, None);
        },
        |_| {},
    )
    .unwrap();
    closed(&found);
    assert_eq!(sites(&found), []);
    assert!(has_via(&found, "t_tail.tail/pair.tail.sd.5.via"));
    assert!(has_via(&found, "t_tail.tail/tail.tail.sd.1.via"));

    // 2. An axis contact taken once inside brackets with a column and once
    // outside (`twice`) has no consistent bracket slot and stays plain.
    let split_axis = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, tail, ground),
                c := column(\"tail\", to = \"top\"),
                right_end(pair, tail, ground),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"down\"),
                t_tail := track(
                    wire(
                        \"tail\",
                        [contacts(left(pair), \"tail\"), contacts(tail, \"tail\"), c],
                        contacts(right(pair), \"tail\"),
                    ),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
";
    let (found, _) = expanded_on_edited_facts(
        split_axis,
        |rows| {
            // Move tail.tail.sd.1 300 nm away from the axis contact pair.tail.sd.5
            // so it is not aligned with it, and move sd.4/sd.6 far away.
            set_window(rows, "pair.tail.sd.4", -5000, None);
            set_window(rows, "pair.tail.sd.5", 0, None);
            set_window(rows, "pair.tail.sd.6", 5000, None);
            set_window(rows, "tail.tail.sd.1", 300, None);
        },
        |_| {},
    )
    .unwrap();
    closed(&found);
    assert_eq!(sites(&found), []);
}
