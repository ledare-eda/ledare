// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The runs' pairs made ([`Constructed`]): each a site of the graph, with its
//! images, or its family's fallback, whose vias the correspondences pair (the
//! module `opposing`'s documentation), and each name's provenance.

use std::collections::{BTreeMap, BTreeSet};

use constructions::Bindings;
use constructions_rust_proto::ledare::routing::ConstructionFamily;
use constructions_rust_proto::ledare::routing::construction::Intent;
use expansion_rust_proto::ledare::stick::Origin;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::{self as graph, Pair, node};
use statements_rust_proto::ledare::{Statement, statement, two_cuts};

use super::super::{Expander, OriginPin, origin, origin_on_pin};
use super::orbits::Orbits;
use super::{Link, Mapped, Opposing, lands_on_track, record_release};

/// What the statements ask of one via slot: whether any names it, the cuts
/// that any states of it, and the layers of its via stack on which
/// `no_end_pads` releases its end pads.
#[derive(Default, PartialEq, Eq)]
struct Asked {
    named: bool,
    cuts: BTreeSet<(bool, i32)>,
    no_end_pads: BTreeSet<String>,
}

/// What `statements`, the graph's orders, withins and distances in `named`,
/// ask of the slot `slot` on a via of net `net` whose stack spans `stack`.
fn asked(
    statements: &[Statement],
    named: &BTreeSet<&str>,
    slot: &str,
    net: &str,
    stack: &BTreeSet<String>,
) -> Asked {
    let mut found = Asked {
        named: named.contains(slot),
        ..Asked::default()
    };
    let has = |at: &[String]| at.iter().any(|a| a == slot);
    for s in statements {
        match &s.kind {
            Some(statement::Kind::SingleCuts(c)) if has(&c.at) => {
                found.named = true;
                found.cuts.insert((true, 0));
            }
            Some(statement::Kind::TwoCuts(t)) if has(&t.at) => {
                found.named = true;
                let along = t.along.as_known().unwrap_or(two_cuts::Axis::X) as i32;
                found.cuts.insert((false, along));
            }
            Some(statement::Kind::NoEndPads(r)) => {
                let hits = has(&r.at);
                if hits {
                    found.named = true;
                }
                if hits || r.at.is_empty() {
                    record_release(&mut found.no_end_pads, &r.nets, &r.layers, net, stack);
                }
            }
            Some(statement::Kind::Ordered(o)) if o.first == slot || o.second == slot => {
                found.named = true;
            }
            Some(statement::Kind::Sided(o)) if o.via == slot || o.other == slot => {
                found.named = true;
            }
            _ => {}
        }
    }
    found
}

/// Whether `statements` or an order of `graph` name both slots, `a` and
/// `b`, as two items.
fn ordered_apart(statements: &[Statement], graph: &graph::Graph, a: &str, b: &str) -> bool {
    let both = |x: &str, y: &str| (x == a && y == b) || (x == b && y == a);
    statements.iter().any(|s| match &s.kind {
        Some(statement::Kind::Ordered(o)) => both(&o.first, &o.second),
        Some(statement::Kind::Sided(o)) => both(&o.via, &o.other),
        _ => false,
    }) || graph
        .orders
        .iter()
        .any(|o| o.items.iter().any(|i| i == a) && o.items.iter().any(|i| i == b))
}

/// The id of a family's item whose name a construction gives it: an item of
/// the lower join's is `vl`, `el`, `al`, `jl` or `sl`, any other the upper
/// one's or both joins'.
fn lower_own(id: &str) -> bool {
    matches!(id, "vl" | "el" | "al" | "jl" | "sl")
}

/// What a construction's item `id` is, in the diagram's words.
fn item_words(id: &str) -> &'static str {
    match id {
        "v" => "the via that both joins share",
        "vu" => "the upper join's via",
        "vl" => "the lower join's via",
        "eu" => "the upper join's escape",
        "el" => "the lower join's escape",
        "au" => "the upper join's access",
        "al" => "the lower join's access",
        "turn" => "the turn of the reaching join's escape",
        "piece" => "the piece along the track",
        "group" => "the copper of the joins on the escapes' metal",
        "su" => "the upper foot's stub on the plates' metal",
        "sl" => "the lower foot's stub on the plates' metal",
        "w" => "the escapes' metal between the two joins",
        "ju" => "the turn of the upper join's escape",
        "jl" => "the turn of the lower join's escape",
        "bridge" => "the bridge on the wire's layer",
        _ => "an item",
    }
}

/// What a site or a fallback of each pair offers, by the pairs' places: the
/// intents that its orbit allows alike, and of its via slots, whether a
/// statement names either and whether the statements hold them two vias
/// (`Bindings::allowed`, `vias_named` and `vias_distinct`).
pub(super) struct Offered {
    allowed: Vec<Vec<Intent>>,
    vias_named: Vec<bool>,
    vias_distinct: Vec<bool>,
}

impl Offered {
    /// Each pair's, and its images' as the transforms of `images` map them,
    /// until none changes.
    fn spread(&mut self, images: &BTreeMap<(String, usize, usize), Transform>) {
        loop {
            let mut changed = false;
            for (&(_, i, j), &t) in images {
                for (a, b) in [(i, j), (j, i)] {
                    let mapped: Vec<Intent> = self.allowed[b]
                        .iter()
                        .map(|&x| constructions::intent_under(t, x))
                        .collect();
                    let before = self.allowed[a].len();
                    self.allowed[a].retain(|x| mapped.contains(x));
                    changed |= self.allowed[a].len() != before;
                    for flags in [&mut self.vias_named, &mut self.vias_distinct] {
                        if flags[b] && !flags[a] {
                            flags[a] = true;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }
}

/// The runs' pairs made, by their places.
pub(super) struct Constructed {
    /// The site of each pair that opens.
    pub sites: Vec<Option<graph::Site>>,
    /// Of each pair that takes its fallback, the via of its upper join
    /// and of its lower one: each the via that its join's escape ends at.
    fallbacks: Vec<Option<(String, String)>>,
}

impl Constructed {
    /// The node that `p`, a point that a correspondence maps, pairs its image's
    /// by: of a pair's join, its fallback's via, none where the pair is a site;
    /// else what the run made of it.
    fn paired_node(&self, orbits: &Orbits, p: &Mapped) -> Option<String> {
        if p.site.is_none() {
            return p.node.clone();
        }
        let (i, is_upper) = orbits.place(p)?;
        if orbits.opens(i) {
            return None;
        }
        let (upper, lower) = self.fallbacks[i].clone()?;
        Some(if is_upper { upper } else { lower })
    }

    /// Whether a site has an image under `correspondence`.
    fn images(&self, correspondence: &str) -> bool {
        (self.sites.iter().flatten())
            .flat_map(|s| &s.images)
            .any(|x| x.correspondence == correspondence)
    }
}

impl Expander<'_> {
    /// What the statements ask of the via slots of each pair of `orbits`, in
    /// `statements` and the graph, and the intents that its orbit allows
    /// alike.
    pub(super) fn offered(&self, orbits: &Orbits, statements: &[Statement]) -> Offered {
        let g = &self.graph;
        let named: BTreeSet<&str> = g
            .orders
            .iter()
            .flat_map(|o| o.items.iter())
            .chain(g.withins.iter().map(|w| &w.item))
            .chain(g.distances.iter().flat_map(|d| [&d.first, &d.second]))
            .map(String::as_str)
            .collect();
        let n = orbits.pairs.len();
        let mut found = Offered {
            allowed: orbits.pairs.iter().map(|o| o.allowed.clone()).collect(),
            vias_named: vec![false; n],
            vias_distinct: vec![false; n],
        };
        for (i, o) in orbits.pairs.iter().enumerate() {
            if !lands_on_track(o.family) {
                continue;
            }
            let (up, low) = (
                constructions::slot_name(&o.site, "upper_via"),
                constructions::slot_name(&o.site, "lower_via"),
            );
            let stack = self.stack_layers(&o.escape, &o.wire);
            let (u, l) = (
                asked(statements, &named, &up, &o.net, &stack),
                asked(statements, &named, &low, &o.net, &stack),
            );
            found.vias_named[i] = u.named || l.named;
            found.vias_distinct[i] = u.cuts.iter().any(|a| l.cuts.iter().any(|b| a != b))
                || u.no_end_pads != l.no_end_pads
                || ordered_apart(statements, g, &up, &low);
        }
        found.spread(&orbits.images);
        found
    }

    /// Makes each pair of `orbits` a site, which isn't in the graph yet, or its
    /// family's fallback, which it adds to the graph, each by what `offered`
    /// says of it.
    pub(super) fn construct(&mut self, orbits: &Orbits, offered: &Offered) -> Constructed {
        let n = orbits.pairs.len();
        let mut made = Constructed {
            sites: vec![None; n],
            fallbacks: vec![None; n],
        };
        for (i, o) in orbits.pairs.iter().enumerate() {
            let family = match constructions::family(o.family) {
                Ok(f) => f,
                Err(e) => {
                    self.fail(o.upper.range(), e);
                    continue;
                }
            };
            let mut bindings = bindings(o);
            bindings.allowed = offered.allowed[i].clone();
            bindings.vias_named = offered.vias_named[i];
            bindings.vias_distinct = offered.vias_distinct[i];
            self.constructions_made.push(o.site.clone());
            if !orbits.opens(i) {
                made.fallbacks[i] = self.fall_back(o, family, &bindings);
                continue;
            }
            match constructions::site(family, &bindings) {
                Ok(site) => {
                    self.site_origins(o, &site);
                    made.sites[i] = Some(site);
                }
                Err(e) => self.fail(o.upper.range(), e),
            }
        }
        made
    }

    /// Makes pair `o`, bound by `bindings`, the fallback of `family`, its
    /// family: the via that its upper join's escape ends at, and that of its
    /// lower one's; `None` where either ends at none, or it is refused.
    fn fall_back(
        &mut self,
        o: &Opposing,
        family: &ConstructionFamily,
        bindings: &Bindings,
    ) -> Option<(String, String)> {
        let upper_right = o.offset > 0;
        let items = match constructions::fallback(family, bindings, upper_right) {
            Ok(items) => items,
            Err(e) => {
                self.fail(o.upper.range(), e);
                return None;
            }
        };
        let named_fallback = family
            .envelope
            .as_option()
            .map(|e| e.fallback_alternative.clone())
            .unwrap_or_default();
        let chosen = if upper_right {
            constructions::mapped(family, Transform::MIRROR_X, &named_fallback)
                .map(|m| m.to.clone())
                .unwrap_or(named_fallback)
        } else {
            named_fallback
        };
        self.fallback_origins(o, &chosen, &items);
        let mut vias: BTreeSet<&str> = BTreeSet::new();
        for node in &items.nodes {
            if let Some(node::Kind::Via(v)) = &node.kind {
                self.vias.insert(v.name.clone());
                vias.insert(&v.name);
            }
        }
        let escaped = |pin: &str| {
            items
                .segments
                .iter()
                .find(|s| s.start == pin && vias.contains(s.end.as_str()))
                .map(|s| s.end.clone())
        };
        let ends = escaped(&o.upper.pin).zip(escaped(&o.lower.pin));
        self.graph.nodes.extend(items.nodes);
        self.graph.segments.extend(items.segments);
        self.graph.accesses.extend(items.accesses);
        self.graph.copper_groups.extend(items.copper_groups);
        ends
    }

    /// Makes the sites of `made` whose pairs are images of each other, or of
    /// themselves, each other's, as `orbits` says.
    pub(super) fn image_sites(&mut self, orbits: &Orbits, made: &mut Constructed) {
        let sites = &mut made.sites;
        for ((c, i, j), &t) in &orbits.images {
            let (i, j) = (*i, *j);
            let o = &orbits.pairs[i];
            let Ok(family) = constructions::family(o.family) else {
                continue;
            };
            if !orbits.opens(i) {
                continue;
            }
            let done = if i == j {
                match sites[i].as_mut() {
                    Some(s) => constructions::self_image(family, t, c, s),
                    None => continue,
                }
            } else {
                let (head, tail) = sites.split_at_mut(j);
                match (head[i].as_mut(), tail[0].as_mut()) {
                    (Some(a), Some(b)) => constructions::images(family, t, c, a, b),
                    _ => continue,
                }
            };
            if let Err(e) = done {
                self.fail(o.upper.range(), e);
            }
        }
    }

    /// Fallbacks: each join that a correspondence maps, by `links`, paired by
    /// its via with its image's, a pair's join's via or a plain join's node,
    /// and nothing that it doesn't map. An `ON_TRACK` pair's via is its
    /// slot, which the correspondence pairs already. Links refused for
    /// incompatible bridge overhangs emit no impossible pair
    /// ([`Orbits::refuses`]).
    pub(super) fn pair_fallbacks(&mut self, orbits: &Orbits, made: &Constructed, links: &[Link]) {
        for link in links {
            if orbits.refuses(link) {
                continue;
            }
            let (Some(first), Some(second)) = (
                made.paired_node(orbits, &link.a),
                made.paired_node(orbits, &link.b),
            ) else {
                continue;
            };
            let Some(correspondence) = self
                .graph
                .correspondences
                .iter_mut()
                .find(|x| x.name == link.correspondence)
            else {
                continue;
            };
            let paired = correspondence.pairs.iter().any(|q| {
                (q.first == first && q.second == second) || (q.first == second && q.second == first)
            });
            if !paired {
                correspondence.pairs.push(Pair {
                    first,
                    second,
                    ..Default::default()
                });
            }
        }
    }

    /// Refuses each correspondence of `links`, but those `refused` already,
    /// that pairs no node, nor any site of `made` with its image: what it
    /// maps is joins of no node, on their contacts' own metal.
    pub(super) fn refuse_pairing_none(
        &mut self,
        made: &Constructed,
        links: &[Link],
        mut refused: BTreeSet<String>,
    ) {
        for link in links {
            let empty = self
                .graph
                .correspondences
                .iter()
                .any(|x| x.name == link.correspondence && x.pairs.is_empty());
            if empty
                && !made.images(&link.correspondence)
                && refused.insert(link.correspondence.clone())
            {
                let message = format!(
                    "{} maps joins of two rows' pairs, but of none of them a node that the graph \
                     pairs with its image: a join that it maps onto one of no via, on its \
                     contact's own metal, pairs nothing",
                    link.correspondence
                );
                self.fail(link.range, message);
            }
        }
    }

    /// The provenance of `site`, of pair `o`: its name and its slots, and
    /// each item of each of its alternatives, each at the join whose it is.
    fn site_origins(&mut self, o: &Opposing, site: &graph::Site) {
        let what = |words: &str| {
            format!(
                "{words} of {}'s construction of one of {} and one of {}",
                o.words, o.upper.set, o.lower.set
            )
        };
        let mut found: Vec<Origin> = vec![origin(
            &site.name,
            o.upper.range(),
            what("the choice of how the two joins join"),
        )];
        for slot in &site.slots {
            let lower = slot.ends_with(".lower_via");
            let range = if lower {
                o.lower.range()
            } else {
                o.upper.range()
            };
            let pin = if lower {
                o.lower.origin_pin.clone()
            } else {
                o.upper.origin_pin.clone()
            };
            let words = if lower {
                "the via that the lower join lands on"
            } else {
                "the via that the upper join lands on"
            };
            found.push(origin_on_pin(slot, range, what(words), pin));
        }
        for alternative in &site.alternatives {
            let prefix = format!("{}.{}.", site.name, alternative.name);
            let names = alternative
                .nodes
                .iter()
                .map(|n| match &n.kind {
                    Some(node::Kind::Via(v)) => (v.name.as_str(), true),
                    Some(node::Kind::Junction(j)) => (j.name.as_str(), false),
                    Some(node::Kind::Pin(p)) => (p.name.as_str(), false),
                    Some(node::Kind::Boundary(b)) => (b.name.as_str(), false),
                    None => ("", false),
                })
                .chain(
                    alternative
                        .segments
                        .iter()
                        .map(|s| (s.name.as_str(), false)),
                )
                .chain(
                    alternative
                        .accesses
                        .iter()
                        .map(|a| (a.name.as_str(), false)),
                )
                .chain(
                    alternative
                        .copper_groups
                        .iter()
                        .map(|g| (g.name.as_str(), false)),
                );
            for (name, is_via) in names {
                let id = name.strip_prefix(&prefix).unwrap_or(name);
                let is_lower = lower_own(id);
                let range = if is_lower {
                    o.lower.range()
                } else {
                    o.upper.range()
                };
                let pin = if !is_via {
                    OriginPin::default()
                } else if is_lower {
                    o.lower.origin_pin.clone()
                } else {
                    o.upper.origin_pin.clone()
                };
                let words = format!(
                    "{}, if the lowering joins them {}",
                    item_words(id),
                    alternative.name
                );
                found.push(origin_on_pin(name, range, what(&words), pin));
            }
        }
        self.site_provenance.extend(found);
    }

    /// The provenance of the fallback `chosen` of pair `o`, its `items`.
    fn fallback_origins(&mut self, o: &Opposing, chosen: &str, items: &constructions::Items) {
        let site = &o.site;
        let names = items
            .nodes
            .iter()
            .map(|n| match &n.kind {
                Some(node::Kind::Via(v)) => (v.name.clone(), true),
                Some(node::Kind::Junction(j)) => (j.name.clone(), false),
                Some(node::Kind::Pin(p)) => (p.name.clone(), false),
                Some(node::Kind::Boundary(b)) => (b.name.clone(), false),
                None => (String::new(), false),
            })
            .chain(items.segments.iter().map(|s| (s.name.clone(), false)))
            .chain(items.accesses.iter().map(|a| (a.name.clone(), false)))
            .chain(items.copper_groups.iter().map(|g| (g.name.clone(), false)))
            .collect::<Vec<_>>();
        for (name, is_via) in names {
            let rest = name.strip_prefix(&format!("{site}.")).unwrap_or(&name);
            let id = match rest {
                "upper_via" => "vu",
                "lower_via" => "vl",
                other => other,
            };
            let is_lower = lower_own(id);
            let range = if is_lower {
                o.lower.range()
            } else {
                o.upper.range()
            };
            let pin = if !is_via {
                OriginPin::default()
            } else if is_lower {
                o.lower.origin_pin.clone()
            } else {
                o.upper.origin_pin.clone()
            };
            let what = format!(
                "{} of {}'s construction {chosen} of one of {} and one of {}, as they stand too \
                 far apart across for another",
                item_words(id),
                o.words,
                o.upper.set,
                o.lower.set
            );
            self.site_provenance
                .push(origin_on_pin(&name, range, what, pin));
        }
    }
}

/// The slots and the accesses of `o` that its family's items bind.
fn bindings(o: &Opposing) -> Bindings {
    // The feet's family names the stubs' layer, the bottom plates'
    // metal, `plate`.
    let lower_layer = if o.family == constructions::FEET_ON_TRACK {
        "plate"
    } else {
        "escape"
    };
    let mut slots: Vec<(&str, &str)> = vec![
        ("upper_pin", &o.upper.pin),
        ("lower_pin", &o.lower.pin),
        (lower_layer, &o.escape),
        ("wire", &o.wire),
    ];
    if let Some((left, right)) = &o.track {
        slots.extend([
            ("track_left", left.as_str()),
            ("track_right", right.as_str()),
        ]);
    }
    let mut bindings = Bindings::new(&o.site, &o.net, &slots);
    bindings.accesses = o.accesses.clone();
    bindings
}
