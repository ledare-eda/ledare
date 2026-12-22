// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check that the dummy switches that a cell's schematic states stand
//! beside their switches (`stray_dummy_switches`): each group of a dummy's
//! fingers joined one to the next by diffusion of its node (`groups`) has a
//! finger beside one of its switch's, with diffusion of the node between them
//! (`joined`).
//!
//! The words and orders are the Python's: a group's fingers from the left,
//! the groups from the bottom left, a finger named by its channel's lower
//! left corner in um. Where the Python asked of every pair of fingers
//! whether diffusion joins them, these ask only of those that a region of
//! the node's diffusion meets both of: diffusion that covers the gap
//! between two fingers is one region (`geometry::regions`, by touch),
//! which meets each, so that a finger's candidates are those that meet a
//! region's bounds with it, found by the index's sweep (`index::meeting`);
//! and a gap is read against that region's diffusion near it alone.

use std::collections::HashMap;

use circuit_rust_proto::ledare::Mosfet;
use geometry::{Rect, covered, regions};
use spacing::Shape as Drawn;

use crate::index::{self, meeting, near};
use crate::{plural, um};

/// A dummy switch as the schematic states it (`DummySwitch` in
/// ledare/schematic/intents.py): the dummy, its switch, and the node whose
/// diffusion they share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DummySwitch<'a> {
    pub dummy: &'a str,
    pub switch: &'a str,
    pub node: &'a str,
}

/// The region between channels `a` and `b` across the extent that they
/// share, in x for channels side by side, in y for one above the other,
/// where they are neighbours that diffusion may join (`_joined`): None of
/// channels that touch, overlap or share no extent.
fn between(a: &Rect, b: &Rect) -> Option<Rect> {
    if a.x1 <= b.x0 || b.x1 <= a.x0 {
        let (left, right) = if a.x1 <= b.x0 { (a, b) } else { (b, a) };
        let (y0, y1) = (a.y0.max(b.y0), a.y1.min(b.y1));
        if y0 >= y1 || left.x1 == right.x0 {
            return None;
        }
        Some(Rect::new(left.x1, y0, right.x0, y1))
    } else if a.y1 <= b.y0 || b.y1 <= a.y0 {
        let (low, high) = if a.y1 <= b.y0 { (a, b) } else { (b, a) };
        let (x0, x1) = (a.x0.max(b.x0), a.x1.min(b.x1));
        if x0 >= x1 || low.y1 == high.y0 {
            return None;
        }
        Some(Rect::new(x0, low.y1, x1, high.y0))
    } else {
        None
    }
}

/// The node's diffusion as the checks read it: its rectangles, grouped into
/// regions, those that touch joined (`geometry::regions`), and each
/// region's bounds.
struct Node {
    rects: Vec<Rect>,
    regions: Vec<Vec<usize>>,
    bounds: Vec<Rect>,
}

impl Node {
    fn new(rects: Vec<Rect>) -> Node {
        let regions = regions(&rects);
        let bounds: Vec<Rect> = (regions.iter())
            .filter_map(|group| Rect::bounding(group.iter().map(|&i| rects[i])))
            .collect();
        Node {
            rects,
            regions,
            bounds,
        }
    }

    /// The pairs, `(i, j)` of `first`'s `i` and `second`'s `j`, that the
    /// node's diffusion joins: neighbours whose region between them it
    /// covers (`_joined`). Diffusion that covers that region is one region
    /// of the node's, which meets both, so the pairs asked are those that
    /// meet one region's bounds, and each region between them is read
    /// against that region's rectangles that meet it alone, each region's
    /// at once, by the index; each pair once, sorted.
    fn joined(&self, first: &[Rect], second: &[Rect]) -> Vec<(usize, usize)> {
        let by_first = near(first, &self.bounds, 0);
        let mut of_region: Vec<Vec<usize>> = vec![Vec::new(); self.bounds.len()];
        for (j, r) in meeting(second, &self.bounds, 0) {
            of_region[r].push(j);
        }
        let mut asked: Vec<Vec<(usize, usize, Rect)>> = vec![Vec::new(); self.bounds.len()];
        for (i, regions) in by_first.iter().enumerate() {
            for &r in regions {
                index::count(of_region[r].len());
                for &j in &of_region[r] {
                    if let Some(gap) = between(&first[i], &second[j]) {
                        asked[r].push((i, j, gap));
                    }
                }
            }
        }
        let mut found = Vec::new();
        for (r, asked) in asked.iter().enumerate() {
            if asked.is_empty() {
                continue;
            }
            let rects: Vec<Rect> = self.regions[r].iter().map(|&k| self.rects[k]).collect();
            let gaps: Vec<Rect> = asked.iter().map(|(_, _, gap)| *gap).collect();
            for ((i, j, gap), over) in asked.iter().zip(near(&gaps, &rects, 0)) {
                index::count(over.len());
                let over = over.into_iter().map(|k| Ok::<_, ()>(rects[k]));
                if covered(gap, over).unwrap_or(false) {
                    found.push((*i, *j));
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// `channels`, grouped where diffusion of the node joins one to the next,
/// each group from the left, the groups from the bottom left (`_groups`):
/// the channels sorted by their lower left corners, y first, stably, and
/// the groups by their first, each a group's places in that order.
fn groups(ordered: &[Rect], node: &Node) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..ordered.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (i, j) in node.joined(ordered, ordered) {
        if j < i {
            let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
            parent[ri] = rj;
        }
    }
    // Each group by its first channel, which comes first in its order.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut of_root: HashMap<usize, usize> = HashMap::new();
    for i in 0..ordered.len() {
        let r = root(&mut parent, i);
        let g = *of_root.entry(r).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[g].push(i);
    }
    groups
}

/// How the dummy switches that a cell's schematic states (`DummySwitch` in
/// ledare/schematic/intents.py) stand apart from their switches, from the
/// cell's own `shapes`: each group of a dummy's fingers, those joined one to
/// the next by diffusion of its node, has a finger beside a finger of its
/// switch, with diffusion of the node between them (`_joined`), as a row draws
/// a dummy that shares that diffusion with its switch; and a dummy or a switch
/// with none of its fingers in the cell. A finger is named by its channel's
/// lower left corner. The fingers are the channels of each device of
/// `mosfets`, as `record`, the fingers that the cell's rows drew, gives them
/// (`fingers::channels`).
pub fn stray_dummy_switches(
    shapes: &[Drawn<'_>],
    statements: &[DummySwitch<'_>],
    record: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
) -> Vec<String> {
    let mut by_device: HashMap<String, Vec<Rect>> = HashMap::new();
    for (device, channel) in fingers::channels(shapes, record, mosfets) {
        by_device.entry(device).or_default().push(channel);
    }
    let fingers_of = |name: &str| -> &[Rect] { by_device.get(name).map_or(&[], Vec::as_slice) };
    let mut problems = Vec::new();
    for statement in statements {
        let where_ = format!(
            "{}, the dummy switch of {} on {}",
            statement.dummy, statement.switch, statement.node
        );
        let (dummies, switches) = (fingers_of(statement.dummy), fingers_of(statement.switch));
        let missing: Vec<&str> = [(statement.dummy, dummies), (statement.switch, switches)]
            .into_iter()
            .filter(|(_, found)| found.is_empty())
            .map(|(name, _)| name)
            .collect();
        if !missing.is_empty() {
            problems.push(format!(
                "{where_}: {} {} no fingers in the cell, so the dummy stands beside no finger of \
                 its switch",
                missing.join(" and "),
                plural(missing.len(), "has", "have")
            ));
            continue;
        }
        let node = Node::new(
            (shapes.iter())
                .filter(|s| s.layer == "diff" && !s.net.is_empty() && s.net == statement.node)
                .map(|s| s.rect)
                .collect(),
        );
        let mut ordered: Vec<Rect> = dummies.to_vec();
        ordered.sort_by_key(|r| (r.y0, r.x0));
        // The dummy's fingers that diffusion joins to a finger of its switch.
        let mut beside = vec![false; ordered.len()];
        for (d, _) in node.joined(&ordered, switches) {
            beside[d] = true;
        }
        for group in groups(&ordered, &node) {
            if group.iter().any(|&d| beside[d]) {
                continue;
            }
            let at: Vec<String> = (group.iter())
                .map(|&d| format!("({}, {})", um(ordered[d].x0), um(ordered[d].y0)))
                .collect();
            problems.push(format!(
                "{where_}: its {} at {} um {} beside no finger of {} with diffusion of {} between \
                 them",
                plural(group.len(), "finger", "fingers"),
                at.join(", "),
                plural(group.len(), "is", "are"),
                statement.switch,
                statement.node
            ));
        }
    }
    problems
}

#[cfg(test)]
#[path = "dummy_switches_tests.rs"]
mod tests;
