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
