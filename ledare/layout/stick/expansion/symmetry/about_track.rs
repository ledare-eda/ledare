// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The axis height of a `mirror_y(..., about = track)` that no pair of points
//! on the track gives: the one height of the track's drawn wires.

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use graph_rust_proto::ledare::routing::node;
use stick_frontend::variant::{Def, Id, Symmetry, Track};

use super::super::classes::{Classes, Shared};
use super::super::opposing;
use super::Expander;

impl Expander<'_> {
    /// For a track-only `mirror_y(..., about = track)` whose axis height is
    /// free (`s.judged.free`), ties the free centre `$centre.<name>.y` to
    /// `track`'s drawn height when `pairs` holds no matched point on `track`:
    /// groups `track`'s drawn wire nodes by actual y-equality in the graph
    /// ([`Self::height_classes`]); if all drawn wire nodes share one height,
    /// pairs one of them with itself so the lowering holds
    /// `$centre.y == track.y`; otherwise refuses at `s.range` with why `track`
    /// has no single height.
    pub(super) fn anchor_about_track(
        &mut self,
        s: &Symmetry,
        track: Id,
        pairs: &mut Vec<(String, String)>,
        mirror_x_pairs: &[(String, String)],
    ) -> bool {
        let Def::Track(t) = &self.variant.thing(track).def else {
            return true;
        };
        let wire_nodes = self.wire_nodes(t);
        let mut all_nodes: BTreeSet<String> = wire_nodes.iter().cloned().collect();
        // Stations landed on `track` (the landings of an `among`'s columns
        // among them) also lie at `track`'s height.
        for (&(_, line), station) in &self.stations {
            if line == track && self.made.contains(&station.name) {
                all_nodes.insert(station.name.clone());
            }
        }
        if pairs
            .iter()
            .any(|(u, v)| all_nodes.contains(u) && all_nodes.contains(v))
        {
            return true;
        }
        if wire_nodes.is_empty() {
            self.fail(
                s.range,
                format!(
                    "this mirror_y names {} as its `about`, which draws no wire to place the axis \
                     height on: draw a wire on {}, or leave `about` out",
                    self.variant.name(track),
                    self.variant.name(track),
                ),
            );
            return false;
        }
        let mut heights = self.height_classes(&all_nodes, mirror_x_pairs);
        let mut components: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for n in &wire_nodes {
            components
                .entry(heights.class(n))
                .or_default()
                .push(n.clone());
        }
        if components.len() == 1 {
            let nodes = components.into_values().next().expect("single component");
            let anchor = nodes
                .iter()
                .find(|n| !self.is_boundary(n))
                .or_else(|| nodes.first())
                .expect("non-empty component")
                .clone();
            pairs.push((anchor.clone(), anchor));
            return true;
        }
        self.fail(
            s.range,
            format!(
                "this mirror_y names {} as its `about`, which has {} separate horizontal runs \
                 that Stick does not hold at one height, so its drawn height is ambiguous: give \
                 `about` a track whose drawn wire holds one height, or pair points on it",
                self.variant.name(track),
                components.len(),
            ),
        );
        false
    }

    /// The nodes that the wires of track `t` draw, each once, in their order.
    fn wire_nodes(&self, t: &Track) -> Vec<String> {
        let mut wire_nodes: Vec<String> = Vec::new();
        let mut wire_seen: BTreeSet<String> = BTreeSet::new();
        let mut push_wire_node = |n: &str| {
            if self.has_node(n) && wire_seen.insert(n.to_string()) {
                wire_nodes.push(n.to_string());
            }
        };
        for &w in &t.wires {
            let Some(made) = self.wires_made.get(&w) else {
                continue;
            };
            if !made.pieces.is_empty() {
                for (_, left, right) in &made.pieces {
                    push_wire_node(left);
                    push_wire_node(right);
                }
            } else {
                for n in &made.metal {
                    push_wire_node(n);
                }
            }
        }
        wire_nodes
    }

    /// Whether the graph's node `name` is a boundary.
    fn is_boundary(&self, name: &str) -> bool {
        self.graph
            .nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Boundary(b)) if b.name == name))
    }

    /// All single-y items in the emitted graph, `all_nodes`, those of the
    /// `about` track, among them, grouped by guaranteed y-equality: horizontal
    /// LEFT/RIGHT segments, `Via.at` / `Via.on`, same-source pins on the track
    /// or continued horizontal rails, zero-distance y constraints
    /// (`max_centre_distance(..., ..., 0)`), and `mirror_x` pairs.
    fn height_classes(
        &self,
        all_nodes: &BTreeSet<String>,
        mirror_x_pairs: &[(String, String)],
    ) -> Classes {
        // Each slot of a construction that lands on a run, and the ends of the
        // piece that it lands on.
        let mut landings: Vec<(String, [&String; 2])> = Vec::new();
        // An `ON_TRACK` or `FEET_ON_TRACK` pair's via slots land on its horizontal run
        // via `Via.on`, so `mirror_x` pairs naming them hold the two runs at
        // one height even before `constructions()` builds the sites/fallbacks.
        for o in &self.opposing {
            if opposing::lands_on_track(o.family)
                && let Some((left, right)) = &o.track
            {
                for slot in ["upper_via", "lower_via"] {
                    landings.push((constructions::slot_name(&o.site, slot), [left, right]));
                }
            }
        }
        // A stepped via stack's upper via lands on its run likewise.
        for s in &self.stepped {
            let slot = constructions::slot_name(&s.site, "high_via");
            landings.push((slot, [&s.track.0, &s.track.1]));
        }
        let slots = landings.iter().map(|(slot, _)| slot.clone());
        let more = all_nodes.iter().cloned().chain(slots);
        let mut heights = Classes::of_graph(&self.graph, Shared::Y, more);
        let mut track_pins_by_source: BTreeMap<&str, &str> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) => {
                    if let Some(span) = v.on.as_option() {
                        heights.unite_known(&v.name, &span.first);
                        heights.unite_known(&v.name, &span.second);
                    }
                }
                Some(node::Kind::Pin(p)) if all_nodes.contains(&p.name) => {
                    match track_pins_by_source.entry(p.source.as_str()) {
                        Entry::Occupied(e) => {
                            heights.unite(e.get(), &p.name);
                        }
                        Entry::Vacant(e) => {
                            e.insert(&p.name);
                        }
                    }
                }
                _ => {}
            }
        }
        for (slot, ends) in &landings {
            for end in ends {
                heights.unite_known(slot, end);
            }
        }
        for d in &self.graph.distances {
            if d.across_y && d.most == 0 {
                heights.unite_known(&d.first, &d.second);
            }
        }
        for (a, b) in mirror_x_pairs {
            heights.unite_known(a, b);
        }
        heights
    }
}

#[cfg(test)]
#[path = "about_track_tests.rs"]
mod tests;
