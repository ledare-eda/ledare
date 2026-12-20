// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each accepted edge joins two trees. The weight of a tree is the sum
//! of the resistances of the edges used to join it, excluding chords.
//! This bounds every path in the tree, conservatively on branched nets.

use std::collections::{BTreeMap, BTreeSet};

use super::Policy;

struct Tree {
    parent: usize,
    size: usize,
    ohms: f64,
    // Keep a port's name, otherwise the lexicographically first name.
    name: usize,
    has_port: bool,
}

fn root(trees: &mut [Tree], mut i: usize) -> usize {
    while trees[i].parent != i {
        trees[i].parent = trees[trees[i].parent].parent;
        i = trees[i].parent;
    }
    i
}

pub(super) fn representatives<'a>(
    nodes: &BTreeSet<&'a str>,
    ports: &[String],
    edges: &mut [(f64, &'a str, &'a str)],
    policy: Policy,
) -> BTreeMap<String, String> {
    let names: Vec<_> = nodes.iter().copied().collect();
    let ids: BTreeMap<_, _> = names.iter().copied().zip(0..).collect();
    let mut trees: Vec<_> = (0..names.len())
        .map(|i| Tree {
            parent: i,
            size: 1,
            ohms: 0.0,
            name: i,
            has_port: false,
        })
        .collect();
    for port in ports {
        trees[ids[port.as_str()]].has_port = true;
    }
    // Endpoints are already ordered. Neither card order nor resistor
    // orientation should settle a tie between two possible merges.
    edges.sort_unstable_by(|(r, a, b), (s, c, d)| r.total_cmp(s).then_with(|| (a, b).cmp(&(c, d))));
    for &(r, a, b) in edges.iter() {
        let mut i = root(&mut trees, ids[a]);
        let mut j = root(&mut trees, ids[b]);
        if i == j || (trees[i].has_port && trees[j].has_port) {
            continue;
        }
        let cost = trees[i].ohms + trees[j].ohms + r;
        if let Policy::Bounded(limit) = policy
            && cost > limit
        {
            continue;
        }
        if trees[i].size < trees[j].size {
            std::mem::swap(&mut i, &mut j);
        }
        if trees[j].has_port || (!trees[i].has_port && trees[j].name < trees[i].name) {
            trees[i].name = trees[j].name;
        }
        trees[i].has_port |= trees[j].has_port;
        trees[i].ohms = cost;
        trees[i].size += trees[j].size;
        trees[j].parent = i;
    }
    ids.into_iter()
        .map(|(node, i)| {
            let group = root(&mut trees, i);
            (node.to_owned(), names[trees[group].name].to_owned())
        })
        .collect()
}
