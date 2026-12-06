// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Floating conductors taken out of an extracted netlist exactly, as the
//! couplings that they add between the nets around them, as floating.py
//! takes them out (its docstring says why; decisions/signoff.md, "A
//! block's fill is extracted as floating metal, ..."): each node that only
//! capacitors touch, but those kept, eliminated, the one of fewest
//! neighbours first, its couplings added between each two of them,
//! C_if·C_jf/ΣC_f. Each sum is Python's, CPython 3.12's compensated sum
//! (`python_sum`) in the order of its dict's keys, as each neighbour was
//! first added, so that the netlist is the same text.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use magic_netlist::{Card as Parsed, Item, Spice};
use net_names::{Card, Raised};

/// What `eliminate` took out: the floating nodes, and the pairs of the
/// other nodes whose capacitance it added to or wrote a new card for
/// (excluding omitted sub-`LEAST_FARADS` pairs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    pub nodes: usize,
    pub pairs: usize,
}

/// The least capacitance that the reduction writes as itself, in farads:
/// Magic's, as Ledare patches its writer (floating.py's `_LEAST_FARADS`).
const LEAST_FARADS: f64 = 1e-21;

/// `farads` as the reduction writes it: in femtofarads, to nine digits, or
/// 0 under `LEAST_FARADS`, as Magic writes it (floating.py's `_written`).
pub(crate) fn written(farads: f64) -> String {
    if farads < LEAST_FARADS {
        return "0".to_string();
    }
    format!("{}f", python_format::format_general(farads * 1e15, 9))
}

/// A node's capacitances to its neighbours, by their names, in the order
/// in which each was added, as a Python dict keeps its keys: a key taken
/// out leaves its place, and added again goes last.
#[derive(Debug, Default)]
struct Neighbours {
    order: Vec<Option<(String, f64)>>,
    at: HashMap<String, usize>,
}

impl Neighbours {
    fn len(&self) -> usize {
        self.at.len()
    }

    /// `value` added to the neighbour `name`'s, which is 0 where it has none.
    fn add(&mut self, name: &str, value: f64) {
        match self.at.get(name) {
            Some(&k) => {
                if let Some((_, held)) = &mut self.order[k] {
                    *held += value;
                }
            }
            None => {
                self.at.insert(name.to_string(), self.order.len());
                // `get(name, 0.0) + value`, as Python added it.
                self.order.push(Some((name.to_string(), 0.0 + value)));
            }
        }
    }

    fn remove(&mut self, name: &str) {
        if let Some(k) = self.at.remove(name) {
            self.order[k] = None;
        }
    }

    fn get(&self, name: &str) -> f64 {
        self.at
            .get(name)
            .and_then(|&k| self.order[k].as_ref())
            .map_or(0.0, |(_, value)| *value)
    }

    /// The neighbours in their dict's order.
    fn iter(&self) -> impl Iterator<Item = (&str, f64)> {
        self.order
            .iter()
            .flatten()
            .map(|(name, value)| (name.as_str(), *value))
    }
}

/// Python's float sum in input order, with the empty sum converted to a float.
pub fn python_sum(values: impl Iterator<Item = f64>) -> f64 {
    cpython_math::builtin_sum(values).unwrap_or(0.0)
}

/// `nodes` unpacked into two, as Python's `a, b = card.nodes` refused others.
fn two<'a>(nodes: &[&'a str]) -> Result<[&'a str; 2], Raised> {
    net_names::two(nodes)
}

/// The pair `a`, `b` in order.
pub(crate) fn pair(a: &str, b: &str) -> (String, String) {
    if a < b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

/// `spice`, an extracted netlist, parsed, with every node that only
/// capacitors touch taken out exactly, but those named in `kept` (the
/// substrate's, where no pin is), and what was taken (floating.py's
/// `eliminate`): a capacitor between two kept nodes keeps its card, with
/// what the floating nodes added; a pair that had none gets a card after the
/// last capacitor, `Cf` and a number its name, the pairs by name. A new
/// pair's capacitance under the least that it writes as itself is omitted
/// where both of its nodes appear on another card; where either would
/// otherwise appear on none, it is written 0.
///
/// # Errors
///
/// What Python raised: a capacitor's value that isn't a number, or a
/// capacitor of other than two nodes.
pub fn eliminate(spice: &Spice, kept: &HashSet<String>) -> Result<(Spice, Taken), Raised> {
    let mut used: HashSet<&str> = spice.pins.iter().map(String::as_str).collect();
    for card in spice.cards() {
        if Card::kind(card)? != 'C' {
            used.extend(Card::nodes(card));
        }
    }
    let mut caps: HashMap<String, Neighbours> = HashMap::new();
    // The nodes in the order that `caps` first held them.
    let mut met: Vec<String> = Vec::new();
    for card in spice.cards() {
        if Card::kind(card)? != 'C' {
            continue;
        }
        // The value read before the nodes are unpacked, as Python
        // evaluated the tuple.
        let value = net_names::number(Card::value(card)?, 0)?;
        let [a, b] = two(&Card::nodes(card))?;
        if a == b {
            continue;
        }
        for node in [a, b] {
            if !caps.contains_key(node) {
                caps.insert(node.to_string(), Neighbours::default());
                met.push(node.to_string());
            }
        }
        caps.get_mut(a).expect("a node met").add(b, value);
        caps.get_mut(b).expect("a node met").add(a, value);
    }
    let floating: HashSet<String> = (met.iter())
        .filter(|node| !used.contains(node.as_str()) && !kept.contains(*node))
        .cloned()
        .collect();
    if floating.is_empty() {
        return Ok((spice.clone(), Taken { nodes: 0, pairs: 0 }));
    }
    let mut added: HashMap<(String, String), f64> = HashMap::new();
    let mut heap: BinaryHeap<Reverse<(usize, String)>> = (floating.iter())
        .map(|node| Reverse((caps[node].len(), node.clone())))
        .collect();
    let mut gone: HashSet<String> = HashSet::new();
    while let Some(Reverse((degree, node))) = heap.pop() {
        if gone.contains(&node) || degree != caps[&node].len() {
            continue;
        }
        gone.insert(node.clone());
        let neighbours = caps.remove(&node).expect("a floating node's capacitances");
        for (other, _) in neighbours.iter() {
            caps.get_mut(other).expect("a neighbour").remove(&node);
        }
        let total = python_sum(neighbours.iter().map(|(_, value)| value));
        let mut names: Vec<&str> = neighbours.iter().map(|(name, _)| name).collect();
        names.sort_unstable();
        if total > 0.0 {
            for (k, i) in names.iter().enumerate() {
                for j in &names[k + 1..] {
                    let c = neighbours.get(i) * neighbours.get(j) / total;
                    caps.get_mut(*i).expect("a neighbour").add(j, c);
                    caps.get_mut(*j).expect("a neighbour").add(i, c);
                    if !floating.contains(*i) && !floating.contains(*j) {
                        *added.entry(pair(i, j)).or_insert(0.0) += c;
                    }
                }
            }
        }
        for other in names {
            if floating.contains(other) && !gone.contains(other) {
                heap.push(Reverse((caps[other].len(), other.to_string())));
            }
        }
    }
    let mut body: Vec<Item> = Vec::with_capacity(spice.body.len());
    let mut written_pairs: HashSet<(String, String)> = HashSet::new();
    let mut last: Option<usize> = None;
    for item in &spice.body {
        let Item::Card(card) = item else {
            body.push(item.clone());
            continue;
        };
        if Card::kind(card)? != 'C' {
            body.push(item.clone());
            continue;
        }
        let [a, b] = two(&Card::nodes(card))?;
        if floating.contains(a) || floating.contains(b) {
            continue;
        }
        let key = pair(a, b);
        let extra = if written_pairs.contains(&key) {
            0.0
        } else {
            added.get(&key).copied().unwrap_or(0.0)
        };
        written_pairs.insert(key);
        let mut card = card.clone();
        if extra != 0.0 {
            let value = written(net_names::number(Card::value(&card)?, 0)? + extra);
            card.words.truncate(3);
            card.words.push(value);
        }
        body.push(Item::Card(card));
        last = Some(body.len() - 1);
    }
    let new: BTreeMap<&(String, String), f64> = (added.iter())
        .filter(|(key, _)| !written_pairs.contains(*key))
        .map(|(key, &c)| (key, c))
        .collect();
    // Coverage count for each node on a written card: initialized to 1 for
    // every node already present on a kept card in `body` or on a nonzero
    // (`>= LEAST_FARADS`) new fill coupling, so nonzero pairs pre-cover their
    // endpoints before any zero pair is considered.
    let mut count: HashMap<&str, usize> = body
        .iter()
        .filter_map(|item| match item {
            Item::Card(card) => Some(card),
            Item::Comment(_) => None,
        })
        .flat_map(Card::nodes)
        .map(|node| (node, 1usize))
        .collect();
    for ((a, b), &c) in &new {
        if c >= LEAST_FARADS {
            count.insert(a.as_str(), 1);
            count.insert(b.as_str(), 1);
        }
    }
    let mut dropped = 0usize;
    let mut zero_kept: Vec<(&str, &str)> = Vec::new();
    for ((a, b), &c) in &new {
        if c < LEAST_FARADS {
            let a = a.as_str();
            let b = b.as_str();
            if count.get(a).copied().unwrap_or(0) > 0 && count.get(b).copied().unwrap_or(0) > 0 {
                dropped += 1;
                continue;
            }
            *count.entry(a).or_insert(0) += 1;
            *count.entry(b).or_insert(0) += 1;
            zero_kept.push((a, b));
        }
    }
    // Prune provisionally retained zero cards whose endpoints are both covered
    // by other cards (for example, `a-b` after `a-c` and `b-d` are retained).
    // Pruning only lowers counts and never lowers a count below 1, so one pass
    // leaves a minimal cover in which every retained zero card is necessary.
    let mut retained_zero: HashSet<(&str, &str)> = HashSet::new();
    for (a, b) in zero_kept {
        if count[a] > 1 && count[b] > 1 {
            *count.get_mut(a).expect("counted node") -= 1;
            *count.get_mut(b).expect("counted node") -= 1;
            dropped += 1;
        } else {
            retained_zero.insert((a, b));
        }
    }
    let mut cards: Vec<Item> = Vec::new();
    for ((a, b), c) in new {
        if c < LEAST_FARADS && !retained_zero.contains(&(a.as_str(), b.as_str())) {
            continue;
        }
        let k = cards.len();
        cards.push(Item::Card(Parsed {
            words: vec![format!("Cf{k}"), a.clone(), b.clone(), written(c)],
            line: 0,
            comment: String::new(),
        }));
    }
    let at = last.map_or(body.len(), |k| k + 1);
    body.splice(at..at, cards);
    let taken = Taken {
        nodes: gone.len(),
        pairs: added.len() - dropped,
    };
    Ok((
        Spice {
            body,
            ..spice.clone()
        },
        taken,
    ))
}
