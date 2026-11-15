//! The keep-off of matched groups' gates, in Rust
//! (proposals/lowering_in_rust.md, step 7): of keep_off.py, the matched
//! groups that ask for no unrelated conductors (`intent_groups`), the
//! crossings that the keep-off finds or takes (`classifying`), and the
//! keep-off's path where nothing asks for it (`kept_off`), every pass's on
//! a request with no statement of the same metal and no such group. The
//! rest of the keep-off, which states its choices and its equal coverage,
//! comes with step 7's last part (7d): until then `kept_off` says where it
//! would need it.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::{Module, Mosfet, Netlist, intent, match_group, module};
use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::Graph;
use graph_rust_proto::ledare::routing::same_metal::Coverage;
use metric::Conflict;
use placing::Footprint;
use request::Request;
use results::Crossing;
use statements::Stated;

/// A matched device's gate that a statement of the same metal holds the
/// routing's metal over (`Gate`): the statement, its coverage, the member,
/// its channel, and the channel as a footprint that moves with its row and
/// frame.
#[derive(Clone, Debug)]
pub struct Gate {
    pub statement: String,
    pub coverage: String,
    pub member: String,
    pub channel: Rect,
    pub at: Footprint,
}

/// What the keep-off states of a lowering (`kept_off`'s result): the gates
/// that the graph's statements of the same metal hold its metal over, the
/// conflict of a choice whose every option the other constraints'
/// differences rule out, if one is, and the shapes that cross a matched
/// band under equal coverage.
#[derive(Clone, Debug, Default)]
pub struct KeptOff {
    pub gates: Vec<Gate>,
    pub ruled_out: Option<Conflict>,
    pub crossed: BTreeSet<Crossing>,
}

/// A module's netlist, an empty one where its body is none, as the
/// Python's message reads an unset field.
fn netlist(module: &Module) -> &Netlist {
    static EMPTY: std::sync::OnceLock<Netlist> = std::sync::OnceLock::new();
    match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => EMPTY.get_or_init(Netlist::default),
    }
}

/// A matched group that asks for no unrelated conductors, named for a
/// reason, with its members; and each member's own nets, its terminals'
/// (`_intent_groups`).
pub type IntentGroups = (
    Vec<(String, Vec<String>)>,
    Ordered<String, BTreeSet<String>>,
);

/// The matched groups that ask for no unrelated conductors, but those that
/// the layout allows them over (`allow_unrelated_conductors`), each named
/// for a reason, with its members that are MOSFETs of the schematic, of
/// two or more; and each member's own nets, its terminals'
/// (`_intent_groups`).
pub fn intent_groups(request: &Request) -> IntentGroups {
    let allowed: Vec<BTreeSet<&str>> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::AllowUnrelatedConductors(a) => {
                Some(a.members.iter().map(String::as_str).collect())
            }
            _ => None,
        })
        .collect();
    let known: Ordered<String, Mosfet> = {
        let mut found = Ordered::new();
        for (name, mosfet) in statements::mosfets(&request.circuit.module) {
            found.insert(name, mosfet);
        }
        found
    };
    let asks = match_group::Geometry::NO_UNRELATED_CONDUCTORS as i32;
    let mut groups = Vec::new();
    let mut own: Ordered<String, BTreeSet<String>> = Ordered::new();
    for i in &netlist(&request.circuit.module).intents {
        let Some(intent::Kind::Match(group)) = &i.kind else {
            continue;
        };
        if !group.geometry.iter().any(|g| g.to_i32() == asks) {
            continue;
        }
        let members: Vec<String> = group
            .members
            .iter()
            .filter(|m| known.contains_key(m.as_str()))
            .cloned()
            .collect();
        let whole: BTreeSet<&str> = group.members.iter().map(String::as_str).collect();
        if members.len() < 2 || allowed.contains(&whole) {
            continue;
        }
        groups.push((
            format!("no unrelated conductors over {}", members.join("/")),
            members.clone(),
        ));
        for m in &members {
            let device = known.get(m.as_str()).expect("a member that is a MOSFET");
            own.insert(
                m.clone(),
                [&device.d, &device.g, &device.s, &device.b]
                    .into_iter()
                    .cloned()
                    .collect(),
            );
        }
    }
    (groups, own)
}

/// `crossings` for `kept_off` (`classifying`): the shapes that cross a
/// matched band under `graph`'s statements of equal coverage as the
/// discovery problem found them, or None for the keep-off to find them in
/// this lowering's problem, which is the discovery problem where the rows'
/// offsets are free (`free`, of `names`) or there are none. Panics on
/// pinned rows where the graph states equal coverage and no crossings are
/// given, where the Python raises AssertionError, a bug's: a lowering on
/// pinned rows is given the crossings that the discovery problem found.
pub fn classifying<'c>(
    graph: &Graph,
    crossings: Option<&'c BTreeSet<Crossing>>,
    names: &[String],
    free: &[String],
) -> Option<&'c BTreeSet<Crossing>> {
    let equal = graph
        .same_metals
        .iter()
        .any(|m| m.coverage.as_known() == Some(Coverage::EQUAL));
    assert!(
        !(crossings.is_none() && equal && !names.is_empty() && free.is_empty()),
        "a lowering on pinned rows takes the crossings that the discovery problem found, and \
         finds none"
    );
    crossings
}

/// What the keep-off states of a lowering of `graph` on `request`
/// (`kept_off`) where nothing asks for it: no gates, no conflict and no
/// crossings, where the graph states no same metal and no matched group
/// asks for no unrelated conductors. None where either does, whose
/// keep-off isn't ported yet (step 7's last part).
pub fn kept_off(request: &Request, graph: &Graph) -> Option<KeptOff> {
    let (groups, _own) = intent_groups(request);
    if graph.same_metals.is_empty() && groups.is_empty() {
        return Some(KeptOff::default());
    }
    None
}

#[cfg(test)]
#[path = "keep_off_tests.rs"]
mod tests;
