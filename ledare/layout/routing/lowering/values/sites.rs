// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A routing graph's construction sites (graph.proto's `Site`;
//! proposals/done/lowering_construction_choices.md, §1 and §2): the places where
//! the lowering chooses one of several constructions, each an alternative
//! subgraph of its own. The crate checks them as stated (`checked`): their
//! names, their alternatives' items and the slots that they bind, and their
//! images under the graph's correspondences, closed both ways; groups the
//! sites that images join into orbits, whose alternatives are chosen
//! together (`Orbit`); finds which alternatives the graph and the
//! statements leave no choice (`Sites::excluded`); and makes the graph
//! that a choice of alternatives draws (`materialized`): the chosen
//! alternatives' items the graph's own, the slots that the graph's orders,
//! withins, distances and correspondences and the statements name resolved
//! to the nodes that those bind, every site gone. A site that a choice
//! leaves out is dropped with everything that names its slots, which the
//! lowering's own builds read (a graph of some sites' alternatives alone);
//! a drawing's choice names every site. Each function is pure: a graph and
//! statements in, a graph and statements or words out.

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Alternative, Graph, Node, Pair, Site};
use ledare_literals::quoted;
use statements::{Relaxed, Stated};

/// The name of `node`, "" where its kind is unset, which the graph's
/// decoding refuses.
pub fn node_name(node: &Node) -> &str {
    match &node.kind {
        Some(Kind::Pin(p)) => &p.name,
        Some(Kind::Junction(j)) => &j.name,
        Some(Kind::Via(v)) => &v.name,
        Some(Kind::Boundary(b)) => &b.name,
        None => "",
    }
}

/// The binary of the solve that is 1 where `site`'s alternative at place
/// `k` among its alternatives is chosen (`binary`): `$site.<site>.<k>`,
/// the place a number after the last dot, so that no two sites' binaries
/// share a name whatever their names hold.
pub fn binary(site: &str, k: usize) -> String {
    format!("{}{site}.{k}", conflicts::SITE)
}

/// The sites that images join, chosen together (`Orbit`): their places
/// among the graph's sites, in the graph's order, and each of the orbit's
/// alternatives, the alternative of each site by its place, in the same
/// order, as the first site's alternatives map onto the others' through
/// the images, in the first site's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orbit {
    pub sites: Vec<usize>,
    pub alternatives: Vec<Vec<usize>>,
}

/// A graph's sites as checked (`checked`): the graph, each site's place by
/// name, each slot's site by name, and the orbits, in the order of their
/// first sites.
#[derive(Clone, Debug)]
pub struct Sites<'g> {
    pub graph: &'g Graph,
    index: HashMap<&'g str, usize>,
    slots: HashMap<&'g str, usize>,
    private: HashSet<&'g str>,
    pub orbits: Vec<Orbit>,
}

/// The names that a site's alternative gives its own items: its nodes and
/// segments, one namespace with the graph's, then its accesses and its
/// copper groups.
fn own_names(alternative: &Alternative) -> impl Iterator<Item = (&'static str, &str)> {
    alternative
        .nodes
        .iter()
        .map(|n| ("node", node_name(n)))
        .chain(
            alternative
                .segments
                .iter()
                .map(|s| ("segment", s.name.as_str())),
        )
        .chain(
            alternative
                .accesses
                .iter()
                .map(|a| ("access", a.name.as_str())),
        )
        .chain(
            alternative
                .copper_groups
                .iter()
                .map(|g| ("copper group", g.name.as_str())),
        )
}

/// The lowering's own name for shapes drawn before the routing that no placed
/// object holds (`graph_order::UNHELD`), refused on sites, slots, and
/// alternative nodes and segments so a site or slot can never shadow or
/// retarget `Sided.other = "existing geometry"` or the proxy's unaliased
/// reserved sentinel.
const UNHELD: &str = "existing geometry";

/// Refuse `name` when it equals `UNHELD`.
fn unreserved(kind: &str, name: &str) -> Result<(), String> {
    if name == UNHELD {
        Err(format!(
            "{kind} {}: the name is the lowering's own, for the shapes drawn before the routing \
             that no object holds; name it otherwise",
            quoted(UNHELD)
        ))
    } else {
        Ok(())
    }
}

/// `name`, refused where it is empty or starts with `$`, the lowering's own
/// names' mark, in the words of `what`.
fn plain(name: &str, what: &dyn Fn() -> String) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!("{}: needs a name", what()));
    }
    if name.starts_with('$') {
        return Err(format!(
            "{} {}: a name that starts with $ is the lowering's own",
            what(),
            quoted(name)
        ));
    }
    Ok(())
}

/// `graph`'s sites as stated, or the first refusal of them, in the graph's
/// order (`checked`): each site's name, nonempty, without a `$`, and
/// unique among the sites, the nodes and the segments; its slots, each so
/// and unique among every site's slots too; at least one alternative, each
/// of a plain name unique among the site's and a tier of at least 0, whose
/// nodes are each of a kind, and whose nodes and segments, accesses and
/// copper groups are each named plainly and uniquely among the graph's and
/// every alternative's; each segment's ends, each via's node and track,
/// each access's pin and landing and each copper group's members and covers'
/// owners naming the graph's nodes or segments or the alternative's own, an
/// access landing on a via of its own; each binding of one of the site's
/// slots, once, to a node of the alternative's own; nothing else of the
/// graph naming a slot but its orders, withins, distances and
/// correspondences' pairs, nor a site's own item; each image of a
/// correspondence of the graph, at most one for each, onto a site of the
/// graph, mapping every alternative once onto a distinct alternative of the
/// image's, pairing nodes of the two alternatives, and stated back by the
/// image as its inverse, its pairs reversed; and the orbits that the images
/// make, each site taking one alternative for each of the orbit's.
pub fn checked(graph: &Graph) -> Result<Sites<'_>, String> {
    let mut taken: HashSet<&str> = graph
        .nodes
        .iter()
        .map(node_name)
        .chain(graph.segments.iter().map(|s| s.name.as_str()))
        .collect();
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut slots: HashMap<&str, usize> = HashMap::new();
    for (i, site) in graph.sites.iter().enumerate() {
        let field = || format!("graph.sites[{i}]");
        plain(&site.name, &|| format!("{}: a site", field()))?;
        unreserved("site", &site.name)?;
        if !taken.insert(site.name.as_str()) || index.insert(site.name.as_str(), i).is_some() {
            return Err(format!(
                "{}: the site {} is named as another site, node or segment is",
                field(),
                quoted(&site.name)
            ));
        }
        for slot in &site.slots {
            plain(slot, &|| format!("site {}: a slot", quoted(&site.name)))?;
            unreserved("slot", slot)?;
            if !taken.insert(slot.as_str()) || slots.insert(slot.as_str(), i).is_some() {
                return Err(format!(
                    "site {}: its slot {} is named as another slot, site, node or segment is",
                    quoted(&site.name),
                    quoted(slot)
                ));
            }
        }
    }
    let mut accesses: HashSet<&str> = graph.accesses.iter().map(|a| a.name.as_str()).collect();
    let mut groups: HashSet<&str> = graph
        .copper_groups
        .iter()
        .map(|g| g.name.as_str())
        .collect();
    for site in &graph.sites {
        if site.alternatives.is_empty() {
            return Err(format!(
                "site {}: has no alternatives, of which the lowering chooses one",
                quoted(&site.name)
            ));
        }
        let mut alternatives: HashSet<&str> = HashSet::new();
        for alternative in &site.alternatives {
            let at = || format!("site {}", quoted(&site.name));
            plain(&alternative.name, &|| format!("{}: an alternative", at()))?;
            if !alternatives.insert(alternative.name.as_str()) {
                return Err(format!(
                    "{}: its alternative {} comes twice",
                    at(),
                    quoted(&alternative.name)
                ));
            }
            let of = || {
                format!(
                    "site {}'s alternative {}",
                    quoted(&site.name),
                    quoted(&alternative.name)
                )
            };
            if alternative.preference_tier < 0 {
                return Err(format!(
                    "{}: a preference tier of {}, which is at least 0",
                    of(),
                    alternative.preference_tier
                ));
            }
            for (k, node) in alternative.nodes.iter().enumerate() {
                if node.kind.is_none() {
                    return Err(format!(
                        "{}: its node {k}'s kind (pin, junction, via or boundary) is unset",
                        of()
                    ));
                }
            }
            for (kind, name) in own_names(alternative) {
                plain(name, &|| format!("{}: a {kind}", of()))?;
                if matches!(kind, "node" | "segment") {
                    unreserved(kind, name)?;
                }
                let fresh = match kind {
                    "node" | "segment" => taken.insert(name),
                    "access" => accesses.insert(name),
                    _ => groups.insert(name),
                };
                if !fresh {
                    return Err(format!(
                        "{}: its {kind} {} is named as another of the graph's or of an \
                         alternative's is",
                        of(),
                        quoted(name)
                    ));
                }
            }
        }
    }
    let mut private: HashSet<&str> = HashSet::new();
    for site in &graph.sites {
        for alternative in &site.alternatives {
            for (kind, name) in own_names(alternative) {
                if matches!(kind, "node" | "segment") {
                    private.insert(name);
                }
            }
        }
    }
    let base: HashSet<&str> = graph
        .nodes
        .iter()
        .map(node_name)
        .chain(graph.segments.iter().map(|s| s.name.as_str()))
        .collect();
    for site in &graph.sites {
        for alternative in &site.alternatives {
            alternative_checked(site, alternative, &base, &slots)?;
        }
    }
    base_refs_checked(graph, &slots, &private)?;
    images_checked(graph, &index)?;
    let orbits = orbits(graph, &index)?;
    Ok(Sites {
        graph,
        index,
        slots,
        private,
        orbits,
    })
}

/// Refuse what `alternative` of `site` names that is neither the graph's
/// (`base`) nor its own, a slot among them, and a binding that isn't of one
/// of the site's slots, once, to a node of its own.
fn alternative_checked(
    site: &Site,
    alternative: &Alternative,
    base: &HashSet<&str>,
    slots: &HashMap<&str, usize>,
) -> Result<(), String> {
    let of = || {
        format!(
            "site {}'s alternative {}",
            quoted(&site.name),
            quoted(&alternative.name)
        )
    };
    let own: HashSet<&str> = alternative
        .nodes
        .iter()
        .map(node_name)
        .chain(alternative.segments.iter().map(|s| s.name.as_str()))
        .collect();
    let vias: HashSet<&str> = alternative
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(v)) => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    let named = |what: &str, name: &str| -> Result<(), String> {
        if slots.contains_key(name) {
            return Err(format!(
                "{}: {what} names the slot {}, which only the graph's orders, withins, \
                 distances and correspondences and the statements may name",
                of(),
                quoted(name)
            ));
        }
        if own.contains(name) || base.contains(name) {
            Ok(())
        } else {
            Err(format!(
                "{}: {what} names {}, which is neither the graph's nor the alternative's own",
                of(),
                quoted(name)
            ))
        }
    };
    for node in &alternative.nodes {
        if let Some(Kind::Via(via)) = &node.kind {
            if let Some(at) = &via.at {
                named(&format!("the via {}", quoted(&via.name)), at)?;
            }
            if let Some(on) = via.on.as_option() {
                for end in [&on.first, &on.second] {
                    named(&format!("the via {}'s track", quoted(&via.name)), end)?;
                }
            }
        }
    }
    for s in &alternative.segments {
        for end in [&s.start, &s.end] {
            named(&format!("the segment {}", quoted(&s.name)), end)?;
        }
    }
    for a in &alternative.accesses {
        named(&format!("the access {}", quoted(&a.name)), &a.pin)?;
        if !vias.contains(a.landing.as_str()) {
            return Err(format!(
                "{}: the access {} lands on {}, which is no via of the alternative's own: an \
                 access lands on a via",
                of(),
                quoted(&a.name),
                quoted(&a.landing)
            ));
        }
        for env in &a.envelope {
            named(&format!("the access {}'s envelope", quoted(&a.name)), env)?;
        }
    }
    for g in &alternative.copper_groups {
        for m in g.members.iter().chain(&g.area_waived) {
            named(&format!("the copper group {}", quoted(&g.name)), m)?;
        }
        for c in &g.covers {
            named(
                &format!("the copper group {}'s cover", quoted(&g.name)),
                &c.owner,
            )?;
            for edge in [&c.left, &c.bottom, &c.right, &c.top] {
                if let Some(e) = edge.as_option() {
                    named(
                        &format!("the copper group {}'s cover edge", quoted(&g.name)),
                        &e.member,
                    )?;
                }
            }
        }
    }
    let mut bound: HashSet<&str> = HashSet::new();
    for b in &alternative.bindings {
        if !site.slots.contains(&b.slot) {
            return Err(format!(
                "{}: binds {}, which is no slot of the site's",
                of(),
                quoted(&b.slot)
            ));
        }
        if !bound.insert(b.slot.as_str()) {
            return Err(format!(
                "{}: binds the slot {} twice",
                of(),
                quoted(&b.slot)
            ));
        }
        if !alternative.nodes.iter().any(|n| node_name(n) == b.node) {
            return Err(format!(
                "{}: binds the slot {} to {}, which is no node of the alternative's own",
                of(),
                quoted(&b.slot),
                quoted(&b.node)
            ));
        }
    }
    Ok(())
}

/// Refuse any base-graph reference to a private alternative item (which must
/// be referenced only through a site's slots) or to a slot outside the
/// allowed slot-bearing fields (`orders`, `withins.item`, `distances`, and
/// `correspondences.pairs`).
fn base_refs_checked(
    graph: &Graph,
    slots: &HashMap<&str, usize>,
    private: &HashSet<&str>,
) -> Result<(), String> {
    let no_private = |what: &str, name: &str| -> Result<(), String> {
        if private.contains(name) {
            Err(format!(
                "{what} names {}, which is a site alternative's private item; reference it \
                 through a slot instead",
                quoted(name)
            ))
        } else {
            Ok(())
        }
    };
    let refused = |what: String, name: &str| -> Result<(), String> {
        if slots.contains_key(name) {
            Err(format!(
                "{what} names the slot {}, which only the graph's orders, withins, distances and \
                 correspondences and the statements may name",
                quoted(name)
            ))
        } else {
            no_private(&what, name)
        }
    };
    for (i, s) in graph.segments.iter().enumerate() {
        for end in [&s.start, &s.end] {
            refused(format!("graph.segments[{i}]"), end)?;
        }
    }
    for (i, node) in graph.nodes.iter().enumerate() {
        if let Some(Kind::Via(via)) = &node.kind {
            for named in via.at.iter().chain(
                via.on
                    .as_option()
                    .iter()
                    .flat_map(|on| [&on.first, &on.second]),
            ) {
                refused(format!("graph.nodes[{i}]"), named)?;
            }
        }
    }
    for (i, a) in graph.accesses.iter().enumerate() {
        for named in [a.pin.as_str(), a.landing.as_str()]
            .into_iter()
            .chain(a.envelope.iter().map(String::as_str))
        {
            refused(format!("graph.accesses[{i}]"), named)?;
        }
    }
    for (i, e) in graph.exports.iter().enumerate() {
        for named in std::iter::once(&e.segment).chain(&e.parts) {
            refused(format!("graph.exports[{i}]"), named)?;
        }
    }
    for (i, g) in graph.copper_groups.iter().enumerate() {
        for named in g
            .members
            .iter()
            .chain(&g.area_waived)
            .chain(g.covers.iter().map(|c| &c.owner))
            .chain(
                g.covers
                    .iter()
                    .flat_map(|c| [&c.left, &c.bottom, &c.right, &c.top])
                    .filter_map(|e| e.as_option().map(|e| &e.member)),
            )
        {
            refused(format!("graph.copper_groups[{i}]"), named)?;
        }
    }
    for (i, c) in graph.correspondences.iter().enumerate() {
        if let Some(about) = c.about.as_option() {
            for named in [&about.first, &about.second] {
                refused(format!("graph.correspondences[{i}].about"), named)?;
            }
        }
        for p in &c.pairs {
            for named in [&p.first, &p.second] {
                no_private(&format!("graph.correspondences[{i}].pairs"), named)?;
            }
        }
    }
    for (i, o) in graph.orders.iter().enumerate() {
        for item in &o.items {
            no_private(&format!("graph.orders[{i}]"), item)?;
        }
    }
    for (i, w) in graph.withins.iter().enumerate() {
        no_private(&format!("graph.withins[{i}].item"), &w.item)?;
        refused(format!("graph.withins[{i}].object"), &w.object)?;
    }
    for (i, d) in graph.distances.iter().enumerate() {
        for named in [&d.first, &d.second] {
            no_private(&format!("graph.distances[{i}]"), named)?;
        }
    }
    Ok(())
}

/// Refuse a site's image that isn't a bijection of its alternatives onto
/// its image's, pairing their own nodes, of a correspondence of the graph,
/// at most one for each correspondence, or that its image doesn't state
/// back as its inverse (`images_checked`).
fn images_checked(graph: &Graph, index: &HashMap<&str, usize>) -> Result<(), String> {
    let correspondences: HashSet<&str> = graph
        .correspondences
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    for site in &graph.sites {
        let at = || format!("site {}", quoted(&site.name));
        let mut seen: HashSet<&str> = HashSet::new();
        for image in &site.images {
            let of = || format!("{}'s image under {}", at(), quoted(&image.correspondence));
            if !correspondences.contains(image.correspondence.as_str()) {
                return Err(format!("{}: names no correspondence of the graph", of()));
            }
            if !seen.insert(image.correspondence.as_str()) {
                return Err(format!(
                    "{}: comes twice, where a correspondence gives one image",
                    of()
                ));
            }
            let Some(&t) = index.get(image.site.as_str()) else {
                return Err(format!(
                    "{}: maps onto {}, which is no site of the graph",
                    of(),
                    quoted(&image.site)
                ));
            };
            let other = &graph.sites[t];
            let mut from: HashSet<&str> = HashSet::new();
            let mut onto: HashSet<&str> = HashSet::new();
            for mapped in &image.alternatives {
                let Some(alternative) = site
                    .alternatives
                    .iter()
                    .find(|a| a.name == mapped.alternative)
                else {
                    return Err(format!(
                        "{}: maps {}, which is no alternative of the site's",
                        of(),
                        quoted(&mapped.alternative)
                    ));
                };
                let Some(target) = other.alternatives.iter().find(|a| a.name == mapped.image)
                else {
                    return Err(format!(
                        "{}: maps {} onto {}, which is no alternative of {}'s",
                        of(),
                        quoted(&mapped.alternative),
                        quoted(&mapped.image),
                        quoted(&other.name)
                    ));
                };
                if !from.insert(mapped.alternative.as_str()) || !onto.insert(mapped.image.as_str())
                {
                    return Err(format!(
                        "{}: maps {} onto {}, where each alternative maps once onto a distinct \
                         one",
                        of(),
                        quoted(&mapped.alternative),
                        quoted(&mapped.image)
                    ));
                }
                for pair in &mapped.nodes {
                    let own =
                        |a: &Alternative, name: &str| a.nodes.iter().any(|n| node_name(n) == name);
                    if !own(alternative, &pair.first) || !own(target, &pair.second) {
                        return Err(format!(
                            "{}: pairs {} with {}, where a pair is of a node of {} and one of {}",
                            of(),
                            quoted(&pair.first),
                            quoted(&pair.second),
                            quoted(&alternative.name),
                            quoted(&target.name)
                        ));
                    }
                }
            }
            if from.len() != site.alternatives.len() || onto.len() != other.alternatives.len() {
                return Err(format!(
                    "{}: maps {} of the site's {} alternatives onto {} of {}'s {}, where it maps \
                     each onto one",
                    of(),
                    from.len(),
                    site.alternatives.len(),
                    onto.len(),
                    quoted(&other.name),
                    other.alternatives.len()
                ));
            }
            let back = other
                .images
                .iter()
                .find(|b| b.correspondence == image.correspondence && b.site == site.name);
            let pairs_of = |mapped: &graph_rust_proto::ledare::routing::AlternativeImage| {
                mapped
                    .nodes
                    .iter()
                    .map(|p| (p.first.clone(), p.second.clone()))
                    .collect::<BTreeSet<(String, String)>>()
            };
            let inverse = back.is_some_and(|back| {
                image.alternatives.iter().all(|mapped| {
                    back.alternatives.iter().any(|b| {
                        b.alternative == mapped.image
                            && b.image == mapped.alternative
                            && pairs_of(b)
                                == pairs_of(mapped)
                                    .into_iter()
                                    .map(|(a, b)| (b, a))
                                    .collect::<BTreeSet<_>>()
                    })
                })
            });
            if !inverse {
                return Err(format!(
                    "{}: {} states no image back under it that maps each alternative back, its \
                     nodes' pairs reversed",
                    of(),
                    quoted(&other.name)
                ));
            }
        }
    }
    Ok(())
}

/// The orbits that the sites' images make (`orbits`), in the order of
/// their first sites: each orbit holds the connected component of sites
/// joined by `SiteImage`s and every alternative of the first site whose
/// propagation along all images is single-valued across the component (so a
/// self-mirrored site keeps its fixed alternatives while dropping swapped
/// pairs). Refused only when no alternative of an orbit is consistent under
/// its images.
fn orbits(graph: &Graph, index: &HashMap<&str, usize>) -> Result<Vec<Orbit>, String> {
    let alternative_of = |site: usize, name: &str| -> usize {
        graph.sites[site]
            .alternatives
            .iter()
            .position(|a| a.name == name)
            .expect("an image's alternative, checked")
    };
    let mut orbit_of: Vec<Option<usize>> = vec![None; graph.sites.len()];
    let mut found: Vec<Orbit> = Vec::new();
    for first in 0..graph.sites.len() {
        if orbit_of[first].is_some() {
            continue;
        }
        // Discover the connected component of sites joined by images.
        let mut seen: BTreeSet<usize> = BTreeSet::from([first]);
        let mut comp_queue = vec![first];
        while let Some(s) = comp_queue.pop() {
            for image in &graph.sites[s].images {
                let t = index[image.site.as_str()];
                if seen.insert(t) {
                    comp_queue.push(t);
                }
            }
        }
        let sites: Vec<usize> = seen.into_iter().collect();
        for &s in &sites {
            orbit_of[s] = Some(found.len());
        }
        // Keep every alternative `k` of `first` that propagates consistently
        // across every image in the component.
        let count = graph.sites[first].alternatives.len();
        let mut alternatives: Vec<Vec<usize>> = Vec::new();
        for k in 0..count {
            let mut at: HashMap<usize, usize> = HashMap::from([(first, k)]);
            let mut queue = vec![first];
            let mut consistent = true;
            while let Some(s) = queue.pop() {
                let cur = at[&s];
                let cur_name = &graph.sites[s].alternatives[cur].name;
                for image in &graph.sites[s].images {
                    let t = index[image.site.as_str()];
                    let onto = image
                        .alternatives
                        .iter()
                        .find(|m| &m.alternative == cur_name)
                        .expect("a bijection, checked");
                    let mapped = alternative_of(t, &onto.image);
                    match at.get(&t) {
                        Some(&known) if known != mapped => {
                            consistent = false;
                            break;
                        }
                        Some(_) => {}
                        None => {
                            at.insert(t, mapped);
                            queue.push(t);
                        }
                    }
                }
                if !consistent {
                    break;
                }
            }
            if consistent {
                alternatives.push(sites.iter().map(|s| at[s]).collect());
            }
        }
        if alternatives.is_empty() {
            return Err(format!(
                "site {}'s images leave no consistent alternative across its orbit",
                quoted(&graph.sites[first].name)
            ));
        }
        found.push(Orbit {
            sites,
            alternatives,
        });
    }
    Ok(found)
}

/// Technology stack and placed-pin net context for evaluating effective
/// `no_end_pads` releases on a candidate via in [`Sites::excluded`],
/// [`Sites::orbit_excluded`], and [`materialized`].
#[derive(Clone, Debug)]
pub struct ReleaseContext<'a> {
    /// Cut steps `(below, above)` from the PDK descriptor (`LayoutRules.cuts`).
    pub cuts: Vec<(&'a [String], &'a str)>,
    /// Metal layer names from the PDK descriptor (`LayoutRules.metals`).
    pub metals: &'a [String],
    /// Placed pin nets by `Pin.source` name (`Request.pins`).
    pub pin_nets: HashMap<&'a str, &'a str>,
}

impl ReleaseContext<'_> {
    /// Metals of a via stack from `bottom` up to `top` (matching
    /// `via_choices::released_metals`). Returns `None` if `cuts` has no chain
    /// from `bottom` to `top`, so callers fall back to raw scope comparison.
    fn stack_metals(&self, bottom: &str, top: &str) -> Option<BTreeSet<String>> {
        let is_metal = |layer: &str| self.metals.iter().any(|m| m == layer);
        let mut found = BTreeSet::new();
        let mut layer = bottom;
        let mut steps = 0;
        while layer != top {
            let (_, above) = self
                .cuts
                .iter()
                .find(|(below, _)| below.iter().any(|b| b == layer))?;
            if is_metal(layer) {
                found.insert(layer.to_string());
            }
            if is_metal(above) {
                found.insert((*above).to_string());
            }
            layer = above;
            steps += 1;
            if steps > self.cuts.len() {
                return None;
            }
        }
        if found.is_empty() && is_metal(bottom) {
            found.insert(bottom.to_string());
        }
        Some(found)
    }
}

/// The canonical end-pad release scope asked of a slot (`ReleaseScope`):
/// `all` for every net and every layer, else the nets released on every layer,
/// the layers released on every net, and the remaining specific `(net, layer)`
/// pairs not subsumed by either.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ReleaseScope<'a> {
    all: bool,
    nets: BTreeSet<&'a str>,
    layers: BTreeSet<&'a str>,
    pairs: BTreeSet<(&'a str, &'a str)>,
}

impl<'a> ReleaseScope<'a> {
    fn record(&mut self, nets: &'a [String], layers: &'a [String]) {
        if self.all {
            return;
        }
        match (nets.is_empty(), layers.is_empty()) {
            (true, true) => {
                self.all = true;
                self.nets.clear();
                self.layers.clear();
                self.pairs.clear();
            }
            (false, true) => {
                for n in nets {
                    self.nets.insert(n.as_str());
                }
                self.pairs.retain(|(n, _)| !self.nets.contains(n));
            }
            (true, false) => {
                for l in layers {
                    self.layers.insert(l.as_str());
                }
                self.pairs.retain(|(_, l)| !self.layers.contains(l));
            }
            (false, false) => {
                for n in nets {
                    for l in layers {
                        if !self.nets.contains(n.as_str()) && !self.layers.contains(l.as_str()) {
                            self.pairs.insert((n.as_str(), l.as_str()));
                        }
                    }
                }
            }
        }
    }

    /// Layers of `stack` effectively released by this scope for a via of `net`.
    fn effective_layers(&self, net: &str, stack: &BTreeSet<String>) -> BTreeSet<String> {
        if self.all || self.nets.contains(net) {
            return stack.clone();
        }
        stack
            .iter()
            .filter(|layer| {
                self.layers.contains(layer.as_str()) || self.pairs.contains(&(net, layer.as_str()))
            })
            .cloned()
            .collect()
    }
}

/// The cuts that statements ask of a via by one of its names
/// (`CutsAsked`): one cut, two along any stated axes, and the net/layer scope
/// on which its end pads are released (`no_end_pads(at = ...)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CutsAsked<'a> {
    one: bool,
    axes: BTreeSet<&'static str>,
    release: ReleaseScope<'a>,
}

/// What `stated_names` gathers from `stated`: each named via's cuts and
/// per-via end-pad release, the global (`at`-empty) end-pad release scope,
/// via-only references (`sided.via`), and other referenced names.
type StatedNames<'a> = (
    HashMap<&'a str, CutsAsked<'a>>,
    ReleaseScope<'a>,
    HashSet<&'a str>,
    HashSet<&'a str>,
);

/// Each name that a statement of `stated` names, with what it asks of it:
/// a via's cuts and release, global (`at`-empty) end-pad releases, a via-only
/// reference (`sided.via`), or another relation (`stated_names`).
fn stated_names(stated: &[Stated]) -> StatedNames<'_> {
    let mut cuts: HashMap<&str, CutsAsked<'_>> = HashMap::new();
    let mut global_release = ReleaseScope::default();
    let mut via_only: HashSet<&str> = HashSet::new();
    let mut other: HashSet<&str> = HashSet::new();
    for s in stated {
        match s {
            Stated::SingleCuts(c) => {
                for v in &c.at {
                    cuts.entry(v).or_default().one = true;
                }
            }
            Stated::TwoCuts(c) => {
                for v in &c.at {
                    cuts.entry(v).or_default().axes.insert(c.along.word());
                }
            }
            Stated::Relaxation(r) if r.kind == Relaxed::NoEndPads => {
                if r.at.is_empty() {
                    global_release.record(&r.nets, &r.layers);
                } else {
                    for v in &r.at {
                        cuts.entry(v)
                            .or_default()
                            .release
                            .record(&r.nets, &r.layers);
                    }
                }
            }
            Stated::Sided(sided) => {
                via_only.insert(sided.via.as_str());
                other.insert(sided.other.as_str());
            }
            Stated::Ordered(order) => {
                other.extend([order.first.as_str(), order.second.as_str()]);
            }
            _ => {}
        }
    }
    (cuts, global_release, via_only, other)
}

impl<'g> Sites<'g> {
    /// Whether the graph has any site.
    pub fn is_empty(&self) -> bool {
        self.graph.sites.is_empty()
    }

    /// The site named `name`, by its place.
    pub fn place(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    /// Refuse any placed object name that collides with a site, a slot, or a
    /// private alternative node or segment, so an order or statement naming a
    /// placed object can never be shadowed by site slot substitution.
    pub fn objects_checked<'a>(
        &self,
        objects: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), String> {
        for obj in objects {
            if let Some(&s) = self.slots.get(obj) {
                return Err(format!(
                    "site {}: its slot {} shadows placed object {}",
                    quoted(&self.graph.sites[s].name),
                    quoted(obj),
                    quoted(obj)
                ));
            }
            if self.index.contains_key(obj) {
                return Err(format!(
                    "site {} collides with placed object {}",
                    quoted(obj),
                    quoted(obj)
                ));
            }
            if self.private.contains(obj) {
                return Err(format!(
                    "site alternative item {} collides with placed object {}",
                    quoted(obj),
                    quoted(obj)
                ));
            }
        }
        Ok(())
    }

    /// The site whose slot is `name`, by its place, None where it is no
    /// slot.
    pub fn slot_site(&self, name: &str) -> Option<usize> {
        self.slots.get(name).copied()
    }

    /// Infer the single net of `via_name` in `alternative` from `pin_nets`
    /// (keyed by `Pin.source`) and `self.graph.exports`, walking undirected
    /// connectivity across segments, accesses, and via `at`/`on` references in
    /// `self.graph` and `alternative` (plus other sites' alternatives if the
    /// direct component has no pin or export yet). Returns `None` if no unique
    /// non-empty net can be inferred.
    fn via_net<'a>(
        &'a self,
        site: usize,
        alternative: &'a Alternative,
        via_name: &'a str,
        pin_nets: &HashMap<&str, &'a str>,
    ) -> Option<&'a str> {
        let mut adj: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
        let mut node_pin_net: HashMap<&'a str, &'a str> = HashMap::new();
        let mut exported: HashMap<&'a str, BTreeSet<&'a str>> = HashMap::new();
        let segments: HashMap<&'a str, (&'a str, &'a str)> = self
            .graph
            .segments
            .iter()
            .chain(&alternative.segments)
            .map(|s| (s.name.as_str(), (s.start.as_str(), s.end.as_str())))
            .collect();
        for export in &self.graph.exports {
            for item in std::iter::once(&export.segment).chain(&export.parts) {
                if let Some(&(start, end)) = segments.get(item.as_str()) {
                    exported.entry(start).or_default().insert(&export.net);
                    exported.entry(end).or_default().insert(&export.net);
                } else {
                    exported
                        .entry(item.as_str())
                        .or_default()
                        .insert(&export.net);
                }
            }
        }
        let add_nodes = |nodes: &'a [Node],
                         adj: &mut HashMap<&'a str, Vec<&'a str>>,
                         node_pin_net: &mut HashMap<&'a str, &'a str>| {
            for n in nodes {
                match &n.kind {
                    Some(Kind::Via(v)) => {
                        if let Some(at) = &v.at {
                            adj.entry(&v.name).or_default().push(at);
                            adj.entry(at).or_default().push(&v.name);
                        }
                        if let Some(on) = v.on.as_option() {
                            for end in [on.first.as_str(), on.second.as_str()] {
                                adj.entry(&v.name).or_default().push(end);
                                adj.entry(end).or_default().push(&v.name);
                            }
                        }
                    }
                    Some(Kind::Pin(p)) => {
                        if let Some(&net) = pin_nets.get(p.source.as_str()) {
                            node_pin_net.insert(&p.name, net);
                        }
                    }
                    _ => {}
                }
            }
        };
        for s in self.graph.segments.iter().chain(&alternative.segments) {
            adj.entry(&s.start).or_default().push(&s.end);
            adj.entry(&s.end).or_default().push(&s.start);
        }
        for a in self.graph.accesses.iter().chain(&alternative.accesses) {
            adj.entry(&a.pin).or_default().push(&a.landing);
            adj.entry(&a.landing).or_default().push(&a.pin);
        }
        add_nodes(&self.graph.nodes, &mut adj, &mut node_pin_net);
        add_nodes(&alternative.nodes, &mut adj, &mut node_pin_net);
        let walk = |adj: &HashMap<&'a str, Vec<&'a str>>,
                    node_pin_net: &HashMap<&'a str, &'a str>|
         -> BTreeSet<&'a str> {
            let mut visited: HashSet<&'a str> = HashSet::new();
            let mut stack = vec![via_name];
            while let Some(cur) = stack.pop() {
                if !visited.insert(cur) {
                    continue;
                }
                if let Some(neighbors) = adj.get(cur) {
                    stack.extend(neighbors.iter().copied());
                }
            }
            let mut found: BTreeSet<&'a str> = visited
                .iter()
                .filter_map(|n| node_pin_net.get(n).copied())
                .collect();
            if found.is_empty() {
                found = visited
                    .iter()
                    .filter_map(|n| exported.get(n))
                    .flatten()
                    .copied()
                    .collect();
            }
            found
        };
        let mut found = walk(&adj, &node_pin_net);
        if found.is_empty() && self.graph.sites.len() > 1 {
            for (other_site, s) in self.graph.sites.iter().enumerate() {
                if other_site == site {
                    continue;
                }
                for alt in &s.alternatives {
                    for seg in &alt.segments {
                        adj.entry(&seg.start).or_default().push(&seg.end);
                        adj.entry(&seg.end).or_default().push(&seg.start);
                    }
                    for acc in &alt.accesses {
                        adj.entry(&acc.pin).or_default().push(&acc.landing);
                        adj.entry(&acc.landing).or_default().push(&acc.pin);
                    }
                    add_nodes(&alt.nodes, &mut adj, &mut node_pin_net);
                }
            }
            found = walk(&adj, &node_pin_net);
        }
        match found.iter().next().copied() {
            Some(net) if found.len() == 1 && !net.is_empty() => Some(net),
            _ => None,
        }
    }

    /// Why the alternative at place `k` of the site at place `site` is no
    /// choice, by what the graph and `stated` name of the site's slots
    /// (`excluded`), None where it is one: it binds no node to a slot that
    /// one of the graph's orders, withins, distances or correspondences'
    /// pairs or a statement names; it binds one node to two slots that
    /// statements ask conflicting cuts of, one cut and two, or two along
    /// either axis, or of which they release the end pads of one alone
    /// (`no_end_pads(at = ...)`); or it makes an order of the graph's or a
    /// statement's of two items one node. One slot's cuts are the cuts of
    /// the node that it binds, whatever the other slots bind. When `context`
    /// supplies the PDK stack and placed pin nets, `no_end_pads` releases on
    /// shared slots are compared by their effective released metals on the
    /// candidate via's net and stack.
    pub fn excluded(
        &self,
        site: usize,
        k: usize,
        stated: &[Stated],
        context: Option<&ReleaseContext<'_>>,
    ) -> Option<String> {
        let s = &self.graph.sites[site];
        let alternative = &s.alternatives[k];
        let of = || {
            format!(
                "site {}'s alternative {}",
                quoted(&s.name),
                quoted(&alternative.name)
            )
        };
        let bound: HashMap<&str, &str> = alternative
            .bindings
            .iter()
            .map(|b| (b.slot.as_str(), b.node.as_str()))
            .collect();
        let (cuts, global_release, via_only, other) = stated_names(stated);
        let graph_named = self.graph_slot_names();
        let vias: HashMap<&str, &graph_rust_proto::ledare::routing::Via> = alternative
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(Kind::Via(v)) => Some((v.name.as_str(), v.as_ref())),
                _ => None,
            })
            .collect();
        for slot in &s.slots {
            let needs_via = cuts.contains_key(slot.as_str()) || via_only.contains(slot.as_str());
            let named =
                graph_named.contains(slot.as_str()) || needs_via || other.contains(slot.as_str());
            if named && !bound.contains_key(slot.as_str()) {
                return Some(format!(
                    "{} binds no node to the slot {}, which the graph or a statement names",
                    of(),
                    quoted(slot)
                ));
            }
            if needs_via
                && let Some(&node) = bound.get(slot.as_str())
                && !vias.contains_key(node)
            {
                return Some(format!(
                    "{} binds {} to the slot {}, which a statement requires to be a via",
                    of(),
                    quoted(node),
                    quoted(slot)
                ));
            }
        }
        let mut by_node: Ordered<&str, Vec<&str>> = Ordered::new();
        for slot in &s.slots {
            if let Some(&node) = bound.get(slot.as_str()) {
                by_node.setdefault(node, Vec::new).push(slot);
            }
        }
        for (node, shared) in by_node.iter() {
            let empty = CutsAsked::default();
            let asked: Vec<&CutsAsked<'_>> = shared
                .iter()
                .map(|slot| cuts.get(slot).unwrap_or(&empty))
                .collect();
            let one = asked.iter().any(|a| a.one);
            let axes: BTreeSet<&str> = asked.iter().flat_map(|a| a.axes.iter().copied()).collect();
            if (one && !axes.is_empty()) || axes.len() > 1 {
                return Some(format!(
                    "{} binds {} to the slots {}, of which statements ask conflicting cuts",
                    of(),
                    quoted(node),
                    names_of(shared)
                ));
            }
            if shared.len() > 1 {
                let release_differs = if let Some(ctx) = context
                    && let Some(via) = vias.get(node)
                    && let Some(stack) = ctx.stack_metals(&via.bottom, &via.top)
                    && let Some(net) = self.via_net(site, alternative, node, &ctx.pin_nets)
                {
                    let eff = |a: &CutsAsked<'_>| -> BTreeSet<String> {
                        let mut layers = a.release.effective_layers(net, &stack);
                        layers.extend(global_release.effective_layers(net, &stack));
                        layers
                    };
                    let first = eff(asked[0]);
                    asked[1..].iter().any(|a| eff(a) != first)
                } else {
                    asked.iter().any(|a| a.release != asked[0].release)
                };
                if release_differs {
                    return Some(format!(
                        "{} binds {} to the slots {}, of which a statement releases the end pads \
                         of some alone or with different net or layer scopes",
                        of(),
                        quoted(node),
                        names_of(shared)
                    ));
                }
            }
        }
        let resolve = |name: &str| -> String {
            match self.slots.get(name) {
                Some(&t) if t == site => bound.get(name).copied().unwrap_or(name).to_string(),
                _ => name.to_string(),
            }
        };
        for o in &self.graph.orders {
            let items: Vec<String> = o.items.iter().map(|i| resolve(i)).collect();
            let collapsed = (0..o.items.len()).any(|i| {
                (i + 1..o.items.len()).any(|j| o.items[i] != o.items[j] && items[i] == items[j])
            });
            if collapsed {
                return Some(format!(
                    "{} makes the order {} of {} an order of one node",
                    of(),
                    quoted(&o.name),
                    names_of(&o.items.iter().map(String::as_str).collect::<Vec<_>>())
                ));
            }
        }
        for d in &self.graph.distances {
            if d.first != d.second
                && (self.slots.contains_key(d.first.as_str())
                    || self.slots.contains_key(d.second.as_str()))
                && resolve(&d.first) == resolve(&d.second)
            {
                return Some(format!(
                    "{} makes the distance {} between {} and {} a distance of one node",
                    of(),
                    quoted(&d.name),
                    quoted(&d.first),
                    quoted(&d.second)
                ));
            }
        }
        for statement in stated {
            match statement {
                Stated::Ordered(order)
                    if order.first != order.second
                        && (self.slots.contains_key(order.first.as_str())
                            || self.slots.contains_key(order.second.as_str()))
                        && resolve(&order.first) == resolve(&order.second) =>
                {
                    return Some(format!(
                        "{} makes the stated order of {} and {} an order of one node",
                        of(),
                        quoted(&order.first),
                        quoted(&order.second)
                    ));
                }
                Stated::Sided(sided)
                    if sided.via != sided.other
                        && (self.slots.contains_key(sided.via.as_str())
                            || self.slots.contains_key(sided.other.as_str()))
                        && resolve(&sided.via) == resolve(&sided.other) =>
                {
                    return Some(format!(
                        "{} makes the stated side of {} against {} a side of one node",
                        of(),
                        quoted(&sided.via),
                        quoted(&sided.other)
                    ));
                }
                _ => {}
            }
        }
        None
    }

    /// The slots that the graph's orders, withins, distances and
    /// correspondences' pairs name.
    fn graph_slot_names(&self) -> HashSet<&'g str> {
        let g = self.graph;
        g.orders
            .iter()
            .flat_map(|o| o.items.iter())
            .chain(g.withins.iter().map(|w| &w.item))
            .chain(g.distances.iter().flat_map(|d| [&d.first, &d.second]))
            .chain(
                g.correspondences
                    .iter()
                    .flat_map(|c| c.pairs.iter().flat_map(|p| [&p.first, &p.second])),
            )
            .map(String::as_str)
            .filter(|n| self.slots.contains_key(n))
            .collect()
    }

    /// Why the orbit at place `orbit`'s alternative at place `k` is no
    /// choice (`orbit_excluded`): the first of its sites' alternatives that
    /// is none (`excluded`), None where each is one.
    pub fn orbit_excluded(
        &self,
        orbit: usize,
        k: usize,
        stated: &[Stated],
        context: Option<&ReleaseContext<'_>>,
    ) -> Option<String> {
        let o = &self.orbits[orbit];
        o.sites
            .iter()
            .zip(&o.alternatives[k])
            .find_map(|(&s, &a)| self.excluded(s, a, stated, context))
    }

    /// The choice of every site of the orbit at place `orbit` that its
    /// alternative at place `k` makes, by the sites' names, in their order.
    pub fn orbit_choice(&self, orbit: usize, k: usize) -> Vec<(String, String)> {
        let o = &self.orbits[orbit];
        o.sites
            .iter()
            .zip(&o.alternatives[k])
            .map(|(&s, &a)| {
                let site = &self.graph.sites[s];
                (site.name.clone(), site.alternatives[a].name.clone())
            })
            .collect()
    }
}

/// `names`, quoted and joined.
fn names_of(names: &[&str]) -> String {
    names
        .iter()
        .map(|n| quoted(n))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The graph and the statements that `choices` of the sites of `sites` make
/// (`materialized`), each choice a site's name with its alternative's: the
/// graph with no site, each chosen alternative's nodes, segments, accesses
/// and copper groups after the graph's own, in the sites' order; every
/// slot of a chosen site that the graph's orders, withins, distances and
/// correspondences' pairs and the statements name in place of the node that
/// the chosen alternative binds; each correspondence with the pairs that
/// the chosen alternatives' images under it give, each once, either way;
/// and of each site that `choices` leaves out, every item and statement
/// that names its slots dropped, as a statement's `at` drops those names,
/// which, emptied, drops the statement, as an empty `at` names no via, and
/// and the site itself kept when `complete` is false so callers can inspect
/// pins referenced by unchosen sites; none of a complete choice.
/// Refused where a choice names no site of the graph or no alternative of
/// its site, comes twice, chooses an alternative that is no choice
/// (`Sites::excluded`), or chooses two sites that are images of each other
/// unlike their images, or where `complete` and a site is left out.
pub fn materialized(
    sites: &Sites<'_>,
    stated: &[Stated],
    choices: &[(String, String)],
    complete: bool,
    context: Option<&ReleaseContext<'_>>,
) -> Result<(Graph, Vec<Stated>), String> {
    let (cuts, _, via_only, other) = stated_names(stated);
    for name in cuts
        .keys()
        .copied()
        .chain(via_only.iter().copied())
        .chain(other.iter().copied())
    {
        if sites.private.contains(name) {
            return Err(format!(
                "statement names {}, which is a site alternative's private item; reference it \
                 through a slot instead",
                quoted(name)
            ));
        }
    }
    let graph = sites.graph;
    let mut chosen: Vec<Option<usize>> = vec![None; graph.sites.len()];
    for (site, alternative) in choices {
        let Some(s) = sites.place(site) else {
            return Err(format!(
                "the choice of {}: names no site of the graph",
                quoted(site)
            ));
        };
        let Some(k) = graph.sites[s]
            .alternatives
            .iter()
            .position(|a| &a.name == alternative)
        else {
            return Err(format!(
                "the choice of site {}: {} is no alternative of the site's",
                quoted(site),
                quoted(alternative)
            ));
        };
        if chosen[s].replace(k).is_some() {
            return Err(format!("the choice of site {}: comes twice", quoted(site)));
        }
        if let Some(why) = sites.excluded(s, k, stated, context) {
            return Err(format!("the choice of site {}: {why}", quoted(site)));
        }
    }
    if complete && let Some(s) = chosen.iter().position(Option::is_none) {
        return Err(format!(
            "the choice of site {}: missing, where a drawing chooses every site's alternative",
            quoted(&graph.sites[s].name)
        ));
    }
    for (s, site) in graph.sites.iter().enumerate() {
        let Some(k) = chosen[s] else { continue };
        for image in &site.images {
            let t = sites.place(&image.site).expect("an image's site, checked");
            let Some(j) = chosen[t] else { continue };
            let mapped = image
                .alternatives
                .iter()
                .find(|m| m.alternative == site.alternatives[k].name)
                .expect("a bijection, checked");
            if mapped.image != graph.sites[t].alternatives[j].name {
                return Err(format!(
                    "the choice of site {}: {}, whose image under {} is {}'s {}, not {}",
                    quoted(&site.name),
                    quoted(&site.alternatives[k].name),
                    quoted(&image.correspondence),
                    quoted(&image.site),
                    quoted(&mapped.image),
                    quoted(&graph.sites[t].alternatives[j].name)
                ));
            }
        }
    }
    // Each slot: Some(node) where its site is chosen and its alternative
    // binds it, None where its site is left out; a slot of a chosen site
    // that its alternative leaves unbound, which `excluded` holds named by
    // nothing, resolves to nothing either.
    let resolve = |name: &str| -> Option<String> {
        let Some(s) = sites.slot_site(name) else {
            return Some(name.to_string());
        };
        let k = chosen[s]?;
        graph.sites[s].alternatives[k]
            .bindings
            .iter()
            .find(|b| b.slot == name)
            .map(|b| b.node.clone())
    };
    let mut plain = graph.clone();
    // The sites left out, kept as they are where the choice may leave some
    // out, which the lowering never draws but reads for the pins that their
    // alternatives reach; none where it is complete.
    plain.sites = if complete {
        Vec::new()
    } else {
        graph
            .sites
            .iter()
            .zip(&chosen)
            .filter(|(_, k)| k.is_none())
            .map(|(site, _)| site.clone())
            .collect()
    };
    for (s, site) in graph.sites.iter().enumerate() {
        let Some(k) = chosen[s] else { continue };
        let alternative = &site.alternatives[k];
        plain.nodes.extend(alternative.nodes.iter().cloned());
        plain.segments.extend(alternative.segments.iter().cloned());
        plain.accesses.extend(alternative.accesses.iter().cloned());
        plain
            .copper_groups
            .extend(alternative.copper_groups.iter().cloned());
    }
    plain.orders = graph
        .orders
        .iter()
        .flat_map(|o| {
            let resolved: Vec<Option<String>> = o.items.iter().map(|i| resolve(i)).collect();
            if resolved.iter().all(Option::is_some) {
                vec![graph_rust_proto::ledare::routing::SpatialOrder {
                    items: resolved.into_iter().map(Option::unwrap).collect(),
                    ..o.clone()
                }]
            } else if !complete {
                // During partial materialization, keep every adjacent pair
                // whose both endpoints resolve (e.g., `(site_A, base)` and
                // `(base, site_B)` in `[site_A, base, site_B]`) so single-orbit
                // and base assembly retain those authored edges.
                resolved
                    .windows(2)
                    .filter_map(|pair| match (&pair[0], &pair[1]) {
                        (Some(first), Some(second)) => {
                            Some(graph_rust_proto::ledare::routing::SpatialOrder {
                                items: vec![first.clone(), second.clone()],
                                ..o.clone()
                            })
                        }
                        _ => None,
                    })
                    .collect()
            } else {
                Vec::new()
            }
        })
        .collect();
    plain.withins = graph
        .withins
        .iter()
        .filter_map(|w| {
            Some(graph_rust_proto::ledare::routing::Within {
                item: resolve(&w.item)?,
                ..w.clone()
            })
        })
        .collect();
    plain.distances = graph
        .distances
        .iter()
        .filter_map(|d| {
            Some(graph_rust_proto::ledare::routing::Distance {
                first: resolve(&d.first)?,
                second: resolve(&d.second)?,
                ..d.clone()
            })
        })
        .collect();
    let kept_site_correspondences: HashSet<&str> = plain
        .sites
        .iter()
        .flat_map(|site| site.images.iter().map(|i| i.correspondence.as_str()))
        .collect();
    let mut keep_correspondence: Vec<bool> = vec![true; plain.correspondences.len()];
    for (c, correspondence) in plain.correspondences.iter_mut().enumerate() {
        let mut pairs: Vec<Pair> = Vec::new();
        let mut seen: HashSet<(String, String)> = HashSet::new();
        let mut keep = |pairs: &mut Vec<Pair>, first: String, second: String| {
            if seen.contains(&(first.clone(), second.clone()))
                || seen.contains(&(second.clone(), first.clone()))
            {
                return;
            }
            seen.insert((first.clone(), second.clone()));
            pairs.push(Pair {
                first,
                second,
                ..Default::default()
            });
        };
        let mut site_supplied = false;
        for p in &graph.correspondences[c].pairs {
            if sites.slot_site(&p.first).is_some() || sites.slot_site(&p.second).is_some() {
                site_supplied = true;
            }
            if let (Some(first), Some(second)) = (resolve(&p.first), resolve(&p.second)) {
                keep(&mut pairs, first, second);
            }
        }
        for (s, site) in graph.sites.iter().enumerate() {
            for image in site
                .images
                .iter()
                .filter(|i| i.correspondence == correspondence.name)
            {
                site_supplied = true;
                let Some(k) = chosen[s] else { continue };
                let t = sites.place(&image.site).expect("an image's site, checked");
                if chosen[t].is_none() {
                    continue;
                }
                let mapped = image
                    .alternatives
                    .iter()
                    .find(|m| m.alternative == site.alternatives[k].name)
                    .expect("a bijection, checked");
                for p in &mapped.nodes {
                    keep(&mut pairs, p.first.clone(), p.second.clone());
                }
            }
        }
        correspondence.pairs = pairs;
        if correspondence.pairs.is_empty()
            && site_supplied
            && !kept_site_correspondences.contains(correspondence.name.as_str())
        {
            keep_correspondence[c] = false;
        }
    }
    let mut kept_index = 0;
    plain.correspondences.retain(|_| {
        let keep = keep_correspondence[kept_index];
        kept_index += 1;
        keep
    });
    let resolved_stated = stated_resolved(stated, &resolve);
    Ok((plain, resolved_stated))
}

/// `stated` with each name that `resolve` maps to a node in its place and
/// each that it maps to nothing dropped (`stated_resolved`): a via of a
/// statement's `at` dropped from it, the statement with it where none is
/// left, and an order or a side of a dropped item dropped; each `at` once.
pub fn stated_resolved(stated: &[Stated], resolve: &dyn Fn(&str) -> Option<String>) -> Vec<Stated> {
    let at_of = |at: &[String]| -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for v in at {
            if let Some(r) = resolve(v)
                && !found.contains(&r)
            {
                found.push(r);
            }
        }
        found
    };
    let mut out = Vec::with_capacity(stated.len());
    for s in stated {
        match s {
            Stated::SingleCuts(c) if !c.at.is_empty() => {
                let at = at_of(&c.at);
                if !at.is_empty() {
                    let mut c = c.clone();
                    c.at = at;
                    out.push(Stated::SingleCuts(c));
                }
            }
            Stated::TwoCuts(c) => {
                let at = at_of(&c.at);
                if !at.is_empty() {
                    let mut c = c.clone();
                    c.at = at;
                    out.push(Stated::TwoCuts(c));
                }
            }
            Stated::Relaxation(r) if r.kind == Relaxed::NoEndPads && !r.at.is_empty() => {
                let at = at_of(&r.at);
                if !at.is_empty() {
                    let mut r = r.clone();
                    r.at = at;
                    out.push(Stated::Relaxation(r));
                }
            }
            Stated::Sided(sided) => {
                if let (Some(via), Some(other)) = (resolve(&sided.via), resolve(&sided.other)) {
                    let mut sided = sided.clone();
                    sided.via = via;
                    sided.other = other;
                    out.push(Stated::Sided(sided));
                }
            }
            Stated::Ordered(order) => {
                if let (Some(first), Some(second)) = (resolve(&order.first), resolve(&order.second))
                {
                    let mut order = order.clone();
                    order.first = first;
                    order.second = second;
                    out.push(Stated::Ordered(order));
                }
            }
            other => out.push(other.clone()),
        }
    }
    out
}

/// Each slot of `graph`'s sites that the alternatives `chosen`, by the
/// sites' names, bind, with the node that the chosen alternative binds to
/// it (`bound`): what a statement that names the slot names once the choice
/// is drawn. A slot of a site that `chosen` leaves out, or that its
/// alternative leaves unbound, is none of them.
pub fn bound(graph: &Graph, chosen: &[(String, String)]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    for (site, alternative) in chosen {
        let Some(a) = graph
            .sites
            .iter()
            .find(|s| &s.name == site)
            .and_then(|s| s.alternatives.iter().find(|a| &a.name == alternative))
        else {
            continue;
        };
        for b in &a.bindings {
            found.insert(b.slot.clone(), b.node.clone());
        }
    }
    found
}

/// The graph and statements that the alternatives `chosen` make
/// (`materialize`), every site chosen, by the site's name, as a drawing
/// request's decision gives them: `materialized`, complete, of `graph`'s
/// sites as checked (`checked`), refused as either refuses.
pub fn materialize(
    graph: &Graph,
    stated: &[Stated],
    chosen: &Ordered<String, String>,
) -> Result<(Graph, Vec<Stated>), String> {
    let sites = checked(graph)?;
    let choices: Vec<(String, String)> =
        chosen.iter().map(|(s, a)| (s.clone(), a.clone())).collect();
    materialized(&sites, stated, &choices, true, None)
}

#[cfg(test)]
#[path = "sites_tests.rs"]
mod tests;
