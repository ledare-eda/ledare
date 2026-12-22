// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A join's via stack two metals or more tall, from a row's contact or gate
//! strap up to its wire's track, joined as the construction catalogue's
//! `stepped_via_stack` offers (routing/constructions.rs; proposals/done/
//! lowering_construction_choices.md, "Step 5, family 5a"; decisions/
//! routing.md, "A join's escape up to a track two metals or more above its
//! contact stacks its vias, but where another net's wire on the contact's
//! metal crosses between, ...").
//!
//! A join of a wire's that escapes from its row to a track two metals or
//! more above the contact's metal stands on one stacked via, a stop of the
//! run, as it did before the catalogue. It opens as a site of
//! `stepped_via_stack` ([`Expander::stack_crowded`]) where another net's wire
//! on the contact's own metal stands on a track between the row and the
//! wire's, so that the escape would cross it: the lowering then chooses
//! between the stacked via, the lower via lifted toward the contact with a
//! step on the metal above it down, or up, over the crossing to the upper via
//! on the track, and a step along the track. The site's upper via lands on
//! the run between its nearest stops, as a pair's do (opposing.rs), and the
//! join's `cuts` and `no_end_pads` name both via slots, `low_via` and
//! `high_via`.
//!
//! A join whose net the block states resistance-critical, or of a row whose
//! MOSFET on its net is a matched group's member, keeps its stacked via, as
//! design intent allows no step of it (`Expander::excepted`). A site opens
//! with its symmetry orbit: a join that a statement maps onto another
//! opened join, as its transform maps the rows, is its image; one that it
//! maps onto a join that could open opens that one in another pass of the
//! expansion (opposing.rs, `Aligned`); one that it maps otherwise keeps its
//! stacked via, with its orbit, in another pass.

use std::collections::{BTreeMap, BTreeSet};

use constructions::{Access, Bindings};
use constructions_rust_proto::ledare::routing::construction::Intent;
use expansion_rust_proto::ledare::stick::Origin;
use graph_rust_proto::ledare::routing::{self as graph, node};
use statements_rust_proto::ledare::{Statement, statement, two_cuts};
use stick_frontend::Span;
use stick_frontend::variant::{Def, Id};

use super::opposing::Aligned;
use super::{Expander, OriginPin, origin, origin_on_pin};

/// A join that opens as a stepped via stack, which
/// [`Expander::stepped_constructions`] makes a site once every statement is
/// written.
#[derive(Clone, Debug)]
pub(super) struct Stepped {
    /// The construction's name, `<wire>/<contact>.stack`, which its slots'
    /// and items' names start with.
    pub site: String,
    pub net: String,
    /// The contact's pin.
    pub pin: String,
    /// The `"<device>.<terminal>"` pin for `Origin.pin`, or `""`.
    pub origin_pin: OriginPin,
    /// The join's place.
    pub range: Span,
    /// Its set, in the diagram's words.
    pub set: String,
    /// The stack's metals: the contact's, the one above it, and the
    /// wire's.
    pub bottom: String,
    pub mid: String,
    pub top: String,
    /// The run's two nodes that its upper via lands between.
    pub track: (String, String),
    /// Whether the contact stands below its track, escaping up.
    pub below: bool,
    /// The contact's access.
    pub access: Access,
    /// The run, in the diagram's words.
    pub words: String,
}

/// The name of a stepped via stack's construction of `contact` on the run
/// `run`.
pub(super) fn site_name(run: &str, contact: &str) -> String {
    format!("{run}/{contact}.stack")
}

/// What a construction's item `id` is, in the diagram's words.
fn item_words(id: &str) -> &'static str {
    match id {
        "v" => "the stacked via",
        "v_low" => "the lower via of the stack",
        "v_high" => "the upper via of the stack, on the track",
        "e" => "the escape",
        "a" => "the access",
        "step" => "the step on the metal between",
        "group" => "the copper of the step and its vias",
        _ => "an item",
    }
}

impl Expander<'_> {
    /// Whether another net's wire on `layer`, the metal of a contact of
    /// `net` in the band `band`, stands on a track of the band's frame
    /// strictly between the band and `track`, the contact's wire's track:
    /// the contact's escape to a stacked via on `track` would cross it.
    pub(super) fn stack_crowded(&self, band: Id, track: Id, net: &str, layer: &str) -> bool {
        let at = |id: Id| self.lines.at.get(&id).copied();
        let (Some((bf, b)), Some((tf, t))) = (at(band), at(track)) else {
            return false;
        };
        if bf != tf {
            return false;
        }
        let (lo, hi) = (b.min(t), b.max(t));
        self.variant.things.iter().any(|thing| {
            let Def::Wire(w) = &thing.def else {
                return false;
            };
            w.net != net
                && w.layer == layer
                && at(w.track).is_some_and(|(f, i)| f == bf && lo < i && i < hi)
        })
    }

    /// The metal right above `layer`, where the wire's metal `top` stands
    /// two metals or more above it: the middle of a stepped via stack.
    pub(super) fn stack_mid(&self, layer: &str, top: &str) -> Option<String> {
        let (b, t) = (self.metal(layer)?, self.metal(top)?);
        (t >= b + 2).then(|| self.metals[b + 1].clone())
    }

    /// The bottom and top metal of a stepped via stack's via slot `name`.
    pub(super) fn stepped_slot_stack(&self, name: &str) -> Option<(String, String)> {
        self.stepped.iter().find_map(|s| {
            if name == constructions::slot_name(&s.site, "low_via") {
                Some((s.bottom.clone(), s.mid.clone()))
            } else if name == constructions::slot_name(&s.site, "high_via") {
                Some((s.mid.clone(), s.top.clone()))
            } else {
                None
            }
        })
    }

    /// Each stepped via stack made a site of the graph, once `statements`,
    /// the layout's, are written (the module's documentation), with its
    /// images under the correspondences that the symmetry statements made;
    /// or, where its orbit can't open as a whole, another pass asked
    /// (`aligned_more`).
    pub(super) fn stepped_constructions(&mut self, statements: &[Statement]) {
        let stepped = std::mem::take(&mut self.stepped);
        if stepped.is_empty() {
            return;
        }
        let n = stepped.len();
        let index: BTreeMap<&str, usize> = stepped
            .iter()
            .enumerate()
            .map(|(i, s)| (s.site.as_str(), i))
            .collect();
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let mut mismatched = vec![false; n];
        let mut more = Aligned::default();
        let known =
            |site: &str| self.aligned.promote.contains(site) || self.aligned.demote.contains(site);
        // Each image once, by its correspondence and its two stacks.
        let mut images: BTreeMap<(String, usize, usize), graph::correspondence::Transform> =
            BTreeMap::new();
        let place = |p: &super::opposing::Mapped| {
            p.site
                .as_ref()
                .and_then(|e| index.get(e.site.as_str()).copied())
        };
        for link in &self.site_links {
            match (place(&link.a), place(&link.b)) {
                (Some(i), Some(j)) => {
                    let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                    parent[ri] = rj;
                    // The transform takes each pin to its image's side of
                    // its track, and a stack onto itself only where it
                    // keeps the rows.
                    let swaps = constructions::swaps_rows(link.transform);
                    let sides = (stepped[i].below == stepped[j].below) != swaps;
                    if !sides || (i == j && swaps) {
                        mismatched[i] = true;
                        mismatched[j] = true;
                    } else {
                        images.insert(
                            (link.correspondence.clone(), i.min(j), i.max(j)),
                            link.transform,
                        );
                    }
                }
                (Some(i), None) | (None, Some(i)) => {
                    let other = if place(&link.a).is_some() {
                        &link.b
                    } else {
                        &link.a
                    };
                    let could = other
                        .node
                        .as_ref()
                        .filter(|_| other.site.is_none())
                        .and_then(|node| self.stepped_plain.get(node).cloned().flatten());
                    match could {
                        Some(site) if !known(&site) => {
                            more.promote.insert(site);
                        }
                        _ => mismatched[i] = true,
                    }
                }
                (None, None) => {}
            }
        }
        // A correspondence gives a stack one image.
        let mut onto: BTreeMap<(String, usize), BTreeSet<usize>> = BTreeMap::new();
        for (c, i, j) in images.keys() {
            onto.entry((c.clone(), *i)).or_default().insert(*j);
            onto.entry((c.clone(), *j)).or_default().insert(*i);
        }
        for ((_, i), them) in &onto {
            if them.len() > 1 {
                mismatched[*i] = true;
            }
        }
        let roots: Vec<usize> = (0..n).map(|i| root(&mut parent, i)).collect();
        let bad: BTreeSet<usize> = (0..n)
            .filter(|&i| mismatched[i])
            .map(|i| roots[i])
            .collect();
        if more.promote.is_empty() {
            more.demote = (0..n)
                .filter(|&i| bad.contains(&roots[i]))
                .map(|i| stepped[i].site.clone())
                .filter(|site| !self.aligned.demote.contains(site))
                .collect();
        }
        if !more.is_empty() {
            self.aligned_more.extend(more);
            return;
        }
        let mut sites: Vec<Option<graph::Site>> = vec![None; n];
        for (i, s) in stepped.iter().enumerate() {
            let Ok(family) = constructions::family(constructions::STEPPED_VIA_STACK) else {
                self.fail(s.range, "the catalogue has no stepped via stack");
                continue;
            };
            let (low, high) = (
                constructions::slot_name(&s.site, "low_via"),
                constructions::slot_name(&s.site, "high_via"),
            );
            let cuts = |slot: &str| -> BTreeSet<(bool, i32)> {
                let has = |at: &[String]| at.iter().any(|a| a == slot);
                statements
                    .iter()
                    .filter_map(|st| match &st.kind {
                        Some(statement::Kind::SingleCuts(c)) if has(&c.at) => Some((true, 0)),
                        Some(statement::Kind::TwoCuts(t)) if has(&t.at) => Some((
                            false,
                            t.along.as_known().unwrap_or(two_cuts::Axis::X) as i32,
                        )),
                        _ => None,
                    })
                    .collect()
            };
            let (lc, hc) = (cuts(&low), cuts(&high));
            let mut bindings = Bindings::new(
                &s.site,
                &s.net,
                &[
                    ("pin", s.pin.as_str()),
                    ("track_left", s.track.0.as_str()),
                    ("track_right", s.track.1.as_str()),
                    ("bottom", s.bottom.as_str()),
                    ("mid", s.mid.as_str()),
                    ("top", s.top.as_str()),
                ],
            );
            bindings.pin_below = s.below;
            bindings.allowed = vec![Intent::STEP_ALLOWED];
            bindings.accesses = [("pin".to_string(), s.access.clone())].into();
            bindings.vias_named = !lc.is_empty() || !hc.is_empty();
            bindings.vias_distinct = lc.iter().any(|a| hc.iter().any(|b| a != b));
            self.constructions_made.push(s.site.clone());
            match constructions::site(family, &bindings) {
                Ok(site) => {
                    self.stepped_origins(s, &site);
                    sites[i] = Some(site);
                }
                Err(e) => self.fail(s.range, e),
            }
        }
        let Ok(family) = constructions::family(constructions::STEPPED_VIA_STACK) else {
            return;
        };
        for ((c, i, j), t) in images {
            let done = if i == j {
                match sites[i].as_mut() {
                    Some(s) => constructions::self_image(family, t, &c, s),
                    None => continue,
                }
            } else {
                let (head, tail) = sites.split_at_mut(j);
                match (head[i].as_mut(), tail[0].as_mut()) {
                    (Some(a), Some(b)) => constructions::images(family, t, &c, a, b),
                    _ => continue,
                }
            };
            if let Err(e) = done {
                self.fail(stepped[i].range, e);
            }
        }
        self.graph.sites.extend(sites.into_iter().flatten());
    }

    /// The provenance of `site`, of the stack `s`: its name, its slots and
    /// each item of each of its alternatives, at the join.
    fn stepped_origins(&mut self, s: &Stepped, site: &graph::Site) {
        let what = |words: &str| {
            format!(
                "{words} of {}'s stack of vias from one of {}",
                s.words, s.set
            )
        };
        let mut found: Vec<Origin> = vec![origin(
            &site.name,
            s.range,
            what("the choice of how the join's vias stack"),
        )];
        for slot in &site.slots {
            let words = if slot.ends_with(".low_via") {
                "the lower via"
            } else {
                "the upper via, on the track,"
            };
            found.push(origin_on_pin(
                slot,
                s.range,
                what(words),
                s.origin_pin.clone(),
            ));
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
                        .map(|x| (x.name.as_str(), false)),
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
                let words = format!(
                    "{}, if the lowering stacks them {}",
                    item_words(id),
                    alternative.name
                );
                let pin = if is_via {
                    s.origin_pin.clone()
                } else {
                    OriginPin::default()
                };
                found.push(origin_on_pin(name, s.range, what(&words), pin));
            }
        }
        self.site_provenance.extend(found);
    }
}
