// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The axis height of a `mirror_y(..., about = track)` that no pair of points
//! on the track gives: the one height of the track's drawn wires.

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{
    boundary::Side as BoundarySide, node, segment::Direction as SegmentDir,
};
use stick_frontend::variant::{Def, Id, Symmetry};

use super::super::opposing;
use super::Expander;

impl Expander<'_> {
    /// For a track-only `mirror_y(..., about = track)` whose axis height is
    /// free (`s.judged.free`), ties the free centre `$centre.<name>.y` to
    /// `track`'s drawn height when `pairs` holds no matched point on `track`:
    /// groups `track`'s drawn wire nodes by actual y-equality in the graph
    /// (horizontal segments, `Via.at`/`Via.on`, pins on one rail source,
    /// zero-distance y constraints from `most_gap(..., ..., 0)`, and `mirror_x`
    /// pairs); if all drawn wire nodes share one height, pairs one of them with
    /// itself so the lowering holds `$centre.y == track.y`; otherwise refuses
    /// at `s.range` with why `track` has no single height.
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
        let is_boundary = |name: &str| {
            self.graph
                .nodes
                .iter()
                .any(|n| matches!(&n.kind, Some(node::Kind::Boundary(b)) if b.name == name))
        };
        let mut wire_nodes: Vec<String> = Vec::new();
        let mut wire_seen: BTreeSet<String> = BTreeSet::new();
        let mut all_nodes: BTreeSet<String> = BTreeSet::new();
        let mut push_wire_node = |n: &str| {
            if self.has_node(n) {
                all_nodes.insert(n.to_string());
                if wire_seen.insert(n.to_string()) {
                    wire_nodes.push(n.to_string());
                }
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
        // Stations landed on `track` (including bracketed column landings) also
        // lie at `track`'s height.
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
        // Group all single-y items in the emitted graph by guaranteed
        // y-equality: horizontal LEFT/RIGHT segments, Via.at / Via.on,
        // same-source pins on `track` or continued horizontal rails,
        // zero-distance y constraints (`most_gap(..., ..., 0)`), and `mirror_x`
        // pairs.
        let mut single_y: BTreeSet<String> = all_nodes.clone();
        let mut pin_source: BTreeMap<String, String> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) => {
                    single_y.insert(v.name.clone());
                }
                Some(node::Kind::Junction(j)) => {
                    single_y.insert(j.name.clone());
                }
                Some(node::Kind::Pin(p)) => {
                    single_y.insert(p.name.clone());
                    pin_source.insert(p.name.clone(), p.source.clone());
                }
                Some(node::Kind::Boundary(b))
                    if matches!(
                        b.side.as_known(),
                        Some(BoundarySide::LEFT | BoundarySide::RIGHT)
                    ) =>
                {
                    single_y.insert(b.name.clone());
                }
                _ => {}
            }
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                single_y.insert(seg.name.clone());
            }
        }
        // An `ON_TRACK` or `FEET_ON_TRACK` pair's via slots land on its horizontal run
        // via `Via.on`, so `mirror_x` pairs naming them hold the two runs at
        // one height even before `constructions()` builds the sites/fallbacks.
        for o in &self.opposing {
            if opposing::lands_on_track(o.family) && o.track.is_some() {
                single_y.insert(constructions::slot_name(&o.site, "upper_via"));
                single_y.insert(constructions::slot_name(&o.site, "lower_via"));
            }
        }
        // A stepped via stack's upper via lands on its run likewise.
        for s in &self.stepped {
            single_y.insert(constructions::slot_name(&s.site, "high_via"));
        }
        let mut parent: BTreeMap<String, String> =
            single_y.iter().map(|n| (n.clone(), n.clone())).collect();
        let find = |parent: &mut BTreeMap<String, String>, start: &str| -> String {
            let mut cur = start.to_string();
            let mut trail = Vec::new();
            while let Some(p) = parent.get(&cur) {
                if *p == cur {
                    break;
                }
                trail.push(cur.clone());
                cur = p.clone();
            }
            for node in trail {
                parent.insert(node, cur.clone());
            }
            cur
        };
        let unite = |parent: &mut BTreeMap<String, String>, a: &str, b: &str| {
            let (ra, rb) = (find(parent, a), find(parent, b));
            if ra != rb {
                let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
                parent.insert(merged, root);
            }
        };
        let pin_continues: BTreeSet<String> = self
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Pin(p)) if p.continues => Some(p.name.clone()),
                _ => None,
            })
            .collect();
        let mut horiz_rail_pins: BTreeMap<String, String> = BTreeMap::new();
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                if single_y.contains(&seg.start) {
                    unite(&mut parent, &seg.name, &seg.start);
                }
                if single_y.contains(&seg.end) {
                    unite(&mut parent, &seg.name, &seg.end);
                }
                for endpoint in [&seg.start, &seg.end] {
                    let is_cont = (seg.continues && endpoint == &seg.start)
                        || pin_continues.contains(endpoint);
                    if is_cont
                        && single_y.contains(endpoint)
                        && let Some(source) = pin_source.get(endpoint)
                    {
                        match horiz_rail_pins.entry(source.clone()) {
                            std::collections::btree_map::Entry::Occupied(e) => {
                                unite(&mut parent, e.get(), endpoint);
                            }
                            std::collections::btree_map::Entry::Vacant(e) => {
                                e.insert(endpoint.clone());
                            }
                        }
                    }
                }
            }
        }
        let mut track_pins_by_source: BTreeMap<&str, String> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) if single_y.contains(&v.name) => {
                    if let Some(at) = &v.at
                        && single_y.contains(at)
                    {
                        unite(&mut parent, &v.name, at);
                    }
                    if let Some(span) = v.on.as_option() {
                        if single_y.contains(&span.first) {
                            unite(&mut parent, &v.name, &span.first);
                        }
                        if single_y.contains(&span.second) {
                            unite(&mut parent, &v.name, &span.second);
                        }
                    }
                }
                Some(node::Kind::Pin(p)) if all_nodes.contains(&p.name) => {
                    match track_pins_by_source.entry(p.source.as_str()) {
                        std::collections::btree_map::Entry::Occupied(e) => {
                            unite(&mut parent, e.get(), &p.name);
                        }
                        std::collections::btree_map::Entry::Vacant(e) => {
                            e.insert(p.name.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        for o in &self.opposing {
            if opposing::lands_on_track(o.family)
                && let Some((left, right)) = &o.track
            {
                for slot in [
                    constructions::slot_name(&o.site, "upper_via"),
                    constructions::slot_name(&o.site, "lower_via"),
                ] {
                    if single_y.contains(left) {
                        unite(&mut parent, &slot, left);
                    }
                    if single_y.contains(right) {
                        unite(&mut parent, &slot, right);
                    }
                }
            }
        }
        for s in &self.stepped {
            let slot = constructions::slot_name(&s.site, "high_via");
            for end in [&s.track.0, &s.track.1] {
                if single_y.contains(end) {
                    unite(&mut parent, &slot, end);
                }
            }
        }
        for d in &self.graph.distances {
            if d.across_y
                && d.most == 0
                && single_y.contains(&d.first)
                && single_y.contains(&d.second)
            {
                unite(&mut parent, &d.first, &d.second);
            }
        }
        for (a, b) in mirror_x_pairs {
            if single_y.contains(a) && single_y.contains(b) {
                unite(&mut parent, a, b);
            }
        }
        let mut components: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for n in &wire_nodes {
            let root = find(&mut parent, n);
            components.entry(root).or_default().push(n.clone());
        }
        if components.len() == 1 {
            let nodes = components.into_values().next().expect("single component");
            let anchor = nodes
                .iter()
                .find(|n| !is_boundary(n))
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
}

#[cfg(test)]
#[path = "about_track_tests.rs"]
mod tests;
