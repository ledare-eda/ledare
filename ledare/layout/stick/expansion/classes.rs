// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which items of the graph share one x, or one height, whatever places the
//! lowering gives them: classes of their names ([`Classes`]), as the graph's
//! own segments, vias and rails hold them together ([`Classes::of_graph`]).

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use graph_rust_proto::ledare::routing::{
    Boundary, Graph, Segment, boundary::Side, node, segment::Direction,
};

/// The coordinate that the items of a class share.
#[derive(Clone, Copy)]
pub(super) enum Shared {
    /// One x, as a vertical run does.
    X,
    /// One height, as a horizontal run does.
    Y,
}

impl Shared {
    /// Whether `segment` runs so that its whole length has the one
    /// coordinate: up or down of an x, left or right of a height.
    pub(super) fn along(self, segment: &Segment) -> bool {
        let direction = segment.direction.as_known();
        match self {
            Shared::X => matches!(direction, Some(Direction::UP | Direction::DOWN)),
            Shared::Y => matches!(direction, Some(Direction::LEFT | Direction::RIGHT)),
        }
    }

    /// Whether `boundary` has the coordinate: a node at the top or the
    /// bottom edge has an x, and one at the left or the right edge a height,
    /// as the lowering skips the other, across the edge.
    fn at(self, boundary: &Boundary) -> bool {
        let side = boundary.side.as_known();
        match self {
            Shared::X => matches!(side, Some(Side::TOP | Side::BOTTOM)),
            Shared::Y => matches!(side, Some(Side::LEFT | Side::RIGHT)),
        }
    }
}

/// Names in classes, each class known by its first name in order, so that
/// the order in which they were united never shows.
#[derive(Default)]
pub(super) struct Classes {
    /// Each name's parent in its class's tree, the class's own name its own.
    parent: BTreeMap<String, String>,
}

impl Classes {
    /// The items of `graph` that have one coordinate `shared`, and `more`
    /// items that have one: every node but a boundary across whose edge the
    /// lowering skips it, and every segment along which it is one. The
    /// segments, the continuations of one placed rail pin (each anchored to
    /// its rail's centre) and `Via.at` hold it equal within one run, rail or
    /// station, while different rails' classes are kept apart.
    pub(super) fn of_graph(
        graph: &Graph,
        shared: Shared,
        more: impl IntoIterator<Item = String>,
    ) -> Self {
        let mut classes = Self::default();
        for name in more {
            classes.add(&name);
        }
        let mut pin_source: BTreeMap<&str, &str> = BTreeMap::new();
        let mut pin_continues: BTreeSet<&str> = BTreeSet::new();
        for n in &graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) => classes.add(&v.name),
                Some(node::Kind::Junction(j)) => classes.add(&j.name),
                Some(node::Kind::Pin(p)) => {
                    classes.add(&p.name);
                    pin_source.insert(&p.name, &p.source);
                    if p.continues {
                        pin_continues.insert(&p.name);
                    }
                }
                Some(node::Kind::Boundary(b)) if shared.at(b) => classes.add(&b.name),
                _ => {}
            }
        }
        let runs = || graph.segments.iter().filter(|s| shared.along(s));
        for seg in runs() {
            classes.add(&seg.name);
        }
        // The first pin that continues each rail along the coordinate.
        let mut rail_pins: BTreeMap<&str, &str> = BTreeMap::new();
        for seg in runs() {
            for endpoint in [&seg.start, &seg.end] {
                if classes.contains(endpoint) {
                    classes.unite(&seg.name, endpoint);
                }
            }
            for endpoint in [&seg.start, &seg.end] {
                let is_cont = (seg.continues && endpoint == &seg.start)
                    || pin_continues.contains(endpoint.as_str());
                if is_cont
                    && classes.contains(endpoint)
                    && let Some(source) = pin_source.get(endpoint.as_str())
                {
                    match rail_pins.entry(source) {
                        Entry::Occupied(e) => {
                            classes.unite(e.get(), endpoint);
                        }
                        Entry::Vacant(e) => {
                            e.insert(endpoint);
                        }
                    }
                }
            }
        }
        for n in &graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && let Some(at) = &v.at
                && classes.contains(at)
            {
                classes.unite(&v.name, at);
            }
        }
        classes
    }

    /// Adds `name`, in a class of its own unless it is there already.
    pub(super) fn add(&mut self, name: &str) {
        if !self.contains(name) {
            self.parent.insert(name.to_string(), name.to_string());
        }
    }

    /// Whether `name` is in a class.
    pub(super) fn contains(&self, name: &str) -> bool {
        self.parent.contains_key(name)
    }

    /// The class of `name`, by its first name; `name` itself where it is in
    /// none.
    pub(super) fn class(&mut self, name: &str) -> String {
        let mut cur = name.to_string();
        let mut trail = Vec::new();
        while let Some(p) = self.parent.get(&cur) {
            if *p == cur {
                break;
            }
            trail.push(cur.clone());
            cur = p.clone();
        }
        for node in trail {
            self.parent.insert(node, cur.clone());
        }
        cur
    }

    /// Makes the classes of `a` and `b`, both in one, one class: its name,
    /// and whether they were two.
    pub(super) fn unite(&mut self, a: &str, b: &str) -> (String, bool) {
        let (ra, rb) = (self.class(a), self.class(b));
        if ra == rb {
            return (ra, false);
        }
        let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
        self.parent.insert(merged, root.clone());
        (root, true)
    }

    /// Makes the classes of `a` and `b` one where both are in one.
    pub(super) fn unite_known(&mut self, a: &str, b: &str) {
        if self.contains(a) && self.contains(b) {
            self.unite(a, b);
        }
    }
}
