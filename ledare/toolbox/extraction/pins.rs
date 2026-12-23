// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where the extraction puts each pin of each block that a layout places, at
//! any depth: points of the parent's resistor networks, each reading a
//! weighted mean of the voltages of the netlist's nodes, which the
//! extraction's typed result records by the pin's instance path and name
//! (proposals/done/names_and_terminals.md, "An instance's port", step 4).
//!
//! Each shape of a placed block's pin, where it stands in the top cell's
//! frame (`flat::placed_pins`), is given to Magic's resistance extraction
//! as a point (`script`; third_party/magic/extresist_points.patch), which
//! Magic carries through each net's network without changing it, and
//! writes, of each tile of the shape's conductor that it covers, the nodes
//! that the point reads with their weights, in the cell's `.res.points`
//! file (`records`). Those are Magic's nodes: the extraction finds each
//! in Magic's netlist (`in_netlist`), carries the weights through its own
//! joins of the nodes of resistors under 1 mΩ (`small_resistors`), a node
//! joined into another passing its weight to it, and through the names it
//! gives the nets (`named`), and records them by the netlist's final names
//! (`recorded`). A shape that no tile of a net's network holds is a point of
//! its net's node where the net is one node; else it is unbound, on no
//! conductor of its net.

use std::collections::{BTreeMap, HashMap, HashSet};

use circuit_rust_proto::ledare::{Package, module::Body};
use extraction_rust_proto::ledare::extraction::{NodeWeight, Pin, PinPoint};
use magic_netlist::Spice;
use net_names::Card;

use crate::flat::PlacedPin;
use crate::readers::{bare, quoted, words};

/// The lines of Magic's script that give it the points of `shapes`, each
/// named by its index, its GDS layer and datatype and its box in nm.
#[must_use]
pub fn script(shapes: &[PlacedPin]) -> Vec<u8> {
    let mut lines = String::new();
    for (k, shape) in shapes.iter().enumerate() {
        let (x0, y0, x1, y1) = shape.rect;
        lines.push_str(&format!(
            "extresist point {k} {} {} {x0}nm {y0}nm {x1}nm {y1}nm\n",
            shape.layer.0, shape.layer.1
        ));
    }
    lines.into_bytes()
}

/// What a point that Magic wrote reads.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    /// Nodes, each by name with its weight.
    Nodes(Vec<(String, f64)>),
    /// The node of a net whose network Magic didn't write, by the net's
    /// name.
    Net(String),
    /// Nothing, for Magic's reason, a word.
    Unbound(String),
}

/// A point that Magic wrote: the index of its shape, where it is in Magic's
/// units, and what it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub shape: usize,
    pub x: i64,
    pub y: i64,
    pub read: Read,
}

/// What Magic wrote of the points of `count` shapes: its points, and the
/// shapes that no network held.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Records {
    pub points: Vec<Point>,
    pub missing: Vec<usize>,
}

/// The shape named `word`, quoted, one of `count`.
fn shape_of(word: &str, count: usize) -> Option<usize> {
    let name = word.strip_prefix('"')?.strip_suffix('"')?;
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    name.parse::<usize>().ok().filter(|&k| k < count)
}

/// The records of `text`, Magic's `.res.points` file `file`, of `count`
/// shapes (third_party/magic/extresist_points.patch), a net's count of
/// delta-to-wye transforms passed by, the last record the shapes given and
/// the point records written, by which the file is whole:
///
/// ```text
/// triangles <count>
/// point "<shape>" <x> <y> nodes <n> "<node>" <weight> ...
/// point "<shape>" <x> <y> net "<net>"
/// point "<shape>" <x> <y> unbound <why>
/// missing "<shape>"
/// end <shapes> <points>
/// ```
///
/// # Errors
///
/// By the file, its line and why, a record of another kind or whose words
/// aren't these, of a shape not given, or a weight that isn't a number at
/// least 0; and by the file, one that doesn't end in its last record, or
/// whose last record isn't of `count` shapes and of its point records, or
/// that misses a shape, neither of a point nor missing, or holds one both:
/// a file that Magic didn't write whole, or of other shapes.
pub fn records(text: &str, file: &str, count: usize) -> Result<Records, String> {
    let mut found = Records::default();
    let mut end: Option<(usize, usize)> = None;
    for (k, line) in python_format::splitlines(text).into_iter().enumerate() {
        let given = words(line);
        let refused = |why: &str| format!("{file}:{}: {why}: {line}", k + 1);
        if end.is_some() && !given.is_empty() {
            return Err(refused("a record after the last, `end`"));
        }
        match given.first().copied() {
            None => {}
            Some("end") => {
                let counts = (given.len() == 3)
                    .then(|| Some((given[1].parse().ok()?, given[2].parse().ok()?)))
                    .flatten()
                    .ok_or_else(|| refused("an end record whose words aren't Magic's"))?;
                end = Some(counts);
            }
            Some("triangles") if given.len() == 2 && given[1].parse::<u64>().is_ok() => {}
            Some("missing") => {
                let shape = (given.len() == 2)
                    .then(|| shape_of(given[1], count))
                    .flatten()
                    .ok_or_else(|| refused("a missing record whose words aren't Magic's"))?;
                found.missing.push(shape);
            }
            Some("point") => {
                let head = (given.len() >= 5)
                    .then(|| {
                        Some((
                            shape_of(given[1], count)?,
                            given[2].parse::<i64>().ok()?,
                            given[3].parse::<i64>().ok()?,
                        ))
                    })
                    .flatten();
                let Some((shape, x, y)) = head else {
                    return Err(refused("a point record whose words aren't Magic's"));
                };
                let read = match (given[4], &given[5..]) {
                    ("nodes", [n, rest @ ..]) => {
                        let n: usize = n
                            .parse()
                            .map_err(|_| refused("a point's count of nodes that isn't one"))?;
                        let names = quoted(line);
                        if rest.len() != 2 * n || names.len() != n + 1 || n == 0 {
                            return Err(refused("a point's nodes that aren't Magic's"));
                        }
                        let mut nodes = Vec::with_capacity(n);
                        for (j, name) in names[1..].iter().enumerate() {
                            let weight = rest[2 * j + 1]
                                .parse::<f64>()
                                .ok()
                                .filter(|w| w.is_finite() && *w >= 0.0)
                                .ok_or_else(|| {
                                    refused("a weight that isn't a number at least 0")
                                })?;
                            nodes.push(((*name).to_string(), weight));
                        }
                        Read::Nodes(nodes)
                    }
                    ("net", [_]) => match quoted(line)[..] {
                        [_, net] => Read::Net(net.to_string()),
                        _ => return Err(refused("a point's net that isn't Magic's")),
                    },
                    ("unbound", [why]) if !why.contains('"') => Read::Unbound((*why).to_string()),
                    _ => return Err(refused("a point record whose words aren't Magic's")),
                };
                found.points.push(Point { shape, x, y, read });
            }
            Some(_) => return Err(refused("a record that the extraction doesn't read")),
        }
    }
    let Some((shapes, points)) = end else {
        return Err(format!(
            "{file} doesn't end in its last record, `end`, as Magic writes it of a file that it \
             wrote whole"
        ));
    };
    if !text.ends_with('\n') {
        return Err(format!(
            "{file} doesn't end in its last record, `end`, with its newline, as Magic writes \
             it of a file that it wrote whole"
        ));
    }
    if shapes != count || points != found.points.len() {
        return Err(format!(
            "{file} ends in a record of {shapes} shapes and {points} points, where the \
             extraction gave Magic {count} shapes and the file has {} points",
            found.points.len()
        ));
    }
    let placed: HashSet<usize> = found.points.iter().map(|point| point.shape).collect();
    let missing: HashSet<usize> = found.missing.iter().copied().collect();
    if let Some(shape) = (0..count).find(|shape| placed.contains(shape) == missing.contains(shape))
    {
        return Err(format!(
            "{file} has shape {shape} {}",
            if placed.contains(&shape) {
                "both of points and missing"
            } else {
                "neither of a point nor missing"
            }
        ));
    }
    Ok(found)
}

/// The nodes of `spice`, Magic's netlist, by the names that Magic's other
/// files give them: each node by itself, and by itself without the `#` of
/// Magic's generated names where that is no other node's name.
fn netlist_names(spice: &Spice) -> HashMap<String, String> {
    let mut nodes: Vec<&str> = spice.pins.iter().map(String::as_str).collect();
    for card in spice.cards() {
        nodes.extend(Card::nodes(card));
    }
    let own: HashSet<&str> = nodes.iter().copied().collect();
    let mut found: HashMap<String, String> = HashMap::new();
    let mut bared: HashMap<&str, Vec<&str>> = HashMap::new();
    for &node in &own {
        found.insert(node.to_string(), node.to_string());
        bared.entry(bare(node)).or_default().push(node);
    }
    for (name, nodes) in bared {
        if let [node] = nodes[..]
            && !own.contains(name)
        {
            found.insert(name.to_string(), node.to_string());
        }
    }
    found
}

/// `records`' points with each node and net that Magic names found in
/// `spice`, Magic's netlist, by its name there, as it is or with the `#`
/// of Magic's generated names, either way; and their shapes that no network
/// held.
///
/// # Errors
///
/// A node or a net that the netlist hasn't, by its name.
pub fn in_netlist(records: Records, spice: &Spice) -> Result<Records, String> {
    let names = netlist_names(spice);
    let find = |name: &str| {
        names
            .get(name)
            .or_else(|| names.get(bare(name)))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "Magic's points read the node {}, which its netlist hasn't",
                    ledare_literals::quoted(name)
                )
            })
    };
    let mut points = Vec::with_capacity(records.points.len());
    for point in records.points {
        let read = match point.read {
            Read::Nodes(nodes) => Read::Nodes(
                nodes
                    .into_iter()
                    .map(|(node, weight)| Ok((find(&node)?, weight)))
                    .collect::<Result<_, String>>()?,
            ),
            Read::Net(net) => Read::Net(find(&net)?),
            unbound @ Read::Unbound(_) => unbound,
        };
        points.push(Point { read, ..point });
    }
    Ok(Records {
        points,
        missing: records.missing,
    })
}

/// `records` with each node renamed by `renamed`, a node absent from it
/// keeping its name: a node joined into another passes its weight to it,
/// as nodes that one name now names are one.
#[must_use]
pub fn renamed(records: Records, renamed: &HashMap<String, String>) -> Records {
    let to = |node: String| renamed.get(&node).cloned().unwrap_or(node);
    let points = (records.points.into_iter())
        .map(|point| {
            let read = match point.read {
                Read::Nodes(nodes) => {
                    let mut summed: BTreeMap<String, f64> = BTreeMap::new();
                    for (node, weight) in nodes {
                        *summed.entry(to(node)).or_insert(0.0) += weight;
                    }
                    Read::Nodes(summed.into_iter().collect())
                }
                Read::Net(net) => Read::Net(to(net)),
                unbound @ Read::Unbound(_) => unbound,
            };
            Point { read, ..point }
        })
        .collect();
    Records {
        points,
        missing: records.missing,
    }
}

/// The net of the flat netlist of `package` that the pin `pin` of the block
/// placed as `path` is on: the instances' module's net that the pin is
/// connected to, as the parent's net where that is a port of the module, at
/// each level, else with the path of its instances (`XX1.mid`); none where
/// the schematic hasn't the path or the pin.
fn pin_net(package: &Package, path: &[String], pin: &str) -> Option<String> {
    let modules: HashMap<&str, _> = (package.modules.iter())
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut module = *modules.get(package.top.as_str())?;
    // Of the module walked, its ports' nets outside it and its own nets'
    // prefix.
    let mut outer: HashMap<String, String> = (module.ports.iter())
        .map(|port| (port.name.clone(), port.name.clone()))
        .collect();
    let mut prefix = String::new();
    for (level, name) in path.iter().enumerate() {
        let Some(Body::Netlist(netlist)) = &module.body else {
            return None;
        };
        let instance = netlist.instances.iter().find(|i| i.name == *name)?;
        let flat = |net: &str| {
            outer
                .get(net)
                .cloned()
                .unwrap_or_else(|| format!("{prefix}{net}"))
        };
        if level + 1 == path.len() {
            let connection = (instance.connections.iter()).find(|c| c.port == pin)?;
            return Some(flat(&connection.net));
        }
        let inner = *modules.get(instance.module.as_str())?;
        outer = (instance.connections.iter())
            .map(|c| (c.port.clone(), flat(&c.net)))
            .collect();
        prefix.push_str(&net_names::inside(name, ""));
        module = inner;
    }
    None
}

/// How far from 1 the sum of a point's weights may be: the rounding of a
/// few dozen sums of doubles that Magic adds, written to 17 digits.
pub const WEIGHTS_SUM: f64 = 1e-9;

/// The record of `shapes`' points of `records`, Magic's points by the
/// netlist's final names, of `spice`, that netlist, its nets' names given by
/// `package`, the schematic, where it is given, and `named` where the
/// netlist's nets are named as its: each placed block's pin, by its instance
/// path and name, in the order of `shapes`, with its points in the order of
/// its shapes and of Magic's records, placed in nm by `um_per_unit`, Magic's
/// micrometres a unit. Each point's nodes are held to be the netlist's, its
/// weights at least 0 and summing to 1 within `WEIGHTS_SUM`, and, where the
/// nets are named as the schematic's, its nodes those of the pin's net.
///
/// # Errors
///
/// A point that Magic leaves unbound, which it does of no point on a net's
/// network, by the pin and the point and Magic's reason; a point whose nodes
/// or weights aren't held so; a place past 64 bits.
pub fn recorded(
    shapes: &[PlacedPin],
    records: &Records,
    spice: &Spice,
    package: Option<&Package>,
    named: bool,
    um_per_unit: f64,
) -> Result<Vec<Pin>, String> {
    let mut nodes: HashSet<&str> = spice.pins.iter().map(String::as_str).collect();
    for card in spice.cards() {
        nodes.extend(Card::nodes(card));
    }
    let spice_nodes = nodes.clone();
    let pin_nets: Vec<Option<String>> = match package {
        Some(p) => shapes
            .iter()
            .map(|shape| pin_net(p, &shape.path, &shape.pin))
            .collect(),
        None => vec![None; shapes.len()],
    };
    // When the netlist's nets are named as the schematic's, pass the
    // schematic's flat nets to `net_names::net` so a net whose name ends like
    // a resistor network's node (`XXCTL.a0`) isn't taken as a node of another
    // net (`XXCTL`). Includes each shape's `pin_net` too, as
    // `net_names::flat_nets` omits child nets that have no schematic device.
    // When `named` is false, renaming may have failed and `spice` may hold
    // Magic's raw names, so `known_nets` stays empty to avoid suppressing
    // `split` on a genuine Magic subnode.
    let mut known_nets: HashSet<String> = HashSet::new();
    if named && let Some(p) = package {
        if let Ok(flat) = net_names::flat_nets(p) {
            known_nets.extend(flat);
        }
        known_nets.extend(pin_nets.iter().flatten().cloned());
    }
    // The nets that resistor networks split, each by its nodes' net
    // (`net_names::net`).
    let split: HashSet<String> = (nodes.iter())
        .map(|node| (*node, net_names::net(node, &known_nets)))
        .filter(|(node, net)| node != net)
        .map(|(_, net)| net)
        .collect();
    let nm = |value: i64| -> Result<i64, String> {
        crate::readers::round(value as f64 * um_per_unit * 1000.0).map_err(|raised| raised.words)
    };
    let mut pins: Vec<Pin> = Vec::new();
    let mut at: HashMap<(&[String], &str), usize> = HashMap::new();
    for shape in shapes {
        at.entry((shape.path.as_slice(), shape.pin.as_str()))
            .or_insert_with(|| {
                pins.push(Pin {
                    instance: shape.path.join("/"),
                    pin: shape.pin.clone(),
                    ..Default::default()
                });
                pins.len() - 1
            });
    }
    let missing: HashSet<usize> = records.missing.iter().copied().collect();
    let mut points: Vec<&Point> = records.points.iter().collect();
    // Magic's order within a shape, the shapes' order between them.
    points.sort_by_key(|point| point.shape);
    let mut by_shape: BTreeMap<usize, Vec<&Point>> = BTreeMap::new();
    for point in points {
        by_shape.entry(point.shape).or_default().push(point);
    }
    for (k, shape) in shapes.iter().enumerate() {
        let pin = &mut pins[at[&(shape.path.as_slice(), shape.pin.as_str())]];
        let named_shape = || {
            format!(
                "{}.{}, its shape {} at ({}, {}) nm",
                shape.path.join("/"),
                shape.pin,
                shape.shape,
                shape.rect.0,
                shape.rect.1
            )
        };
        if missing.contains(&k) {
            let (unbound, nodes) = match (package.is_some(), pin_nets[k].as_deref()) {
                (false, _) => (
                    "the extraction isn't given the schematic, which says which net the pin is on"
                        .to_string(),
                    Vec::new(),
                ),
                (true, None) => ("the schematic has no such pin".to_string(), Vec::new()),
                (true, Some(net)) if nodes.contains(net) && !split.contains(net) => (
                    String::new(),
                    vec![NodeWeight {
                        node: net.to_string(),
                        weight: 1.0,
                        ..Default::default()
                    }],
                ),
                (true, Some(net)) if nodes.contains(net) || split.contains(net) => (
                    format!(
                        "no tile of the pin's conductor that its shape covers is on its net \
                         {net}'s network"
                    ),
                    Vec::new(),
                ),
                (true, Some(net)) => (format!("its net {net} isn't in the netlist"), Vec::new()),
            };
            pin.points.push(PinPoint {
                shape: shape.shape,
                x_nm: shape.rect.0,
                y_nm: shape.rect.1,
                nodes,
                unbound,
                ..Default::default()
            });
            continue;
        }
        for point in by_shape.get(&k).map_or(&[][..], Vec::as_slice) {
            let nodes = match &point.read {
                Read::Nodes(nodes) => nodes
                    .iter()
                    .map(|(node, weight)| NodeWeight {
                        node: node.clone(),
                        weight: *weight,
                        ..Default::default()
                    })
                    .collect(),
                Read::Net(net) => vec![NodeWeight {
                    node: net.clone(),
                    weight: 1.0,
                    ..Default::default()
                }],
                Read::Unbound(why) => {
                    return Err(format!(
                        "Magic left a point of the pin {} at ({}, {}) in its units unbound: {why}",
                        named_shape(),
                        point.x,
                        point.y
                    ));
                }
            };
            let net = named.then_some(()).and(pin_nets[k].as_deref());
            held(&nodes, &spice_nodes, net, &known_nets).map_err(|why| {
                format!(
                    "a point of the pin {} at ({}, {}) in Magic's units {why}",
                    named_shape(),
                    point.x,
                    point.y
                )
            })?;
            pin.points.push(PinPoint {
                shape: shape.shape,
                x_nm: nm(point.x)?,
                y_nm: nm(point.y)?,
                nodes,
                unbound: String::new(),
                ..Default::default()
            });
        }
    }
    Ok(pins)
}

/// Why `weights`, a point's, aren't held, if they aren't: each node one of
/// `nodes`, the netlist's, and of `net` where it is given (`net_names::net`
/// against `known_nets`), each weight at least 0 and their sum 1 within
/// `WEIGHTS_SUM`.
fn held(
    weights: &[NodeWeight],
    nodes: &HashSet<&str>,
    net: Option<&str>,
    known_nets: &HashSet<String>,
) -> Result<(), String> {
    let mut sum = 0.0;
    for weight in weights {
        if !nodes.contains(weight.node.as_str()) {
            return Err(format!(
                "reads the node {}, which the netlist hasn't",
                weight.node
            ));
        }
        if let Some(net) = net
            && net_names::net(&weight.node, known_nets) != net
        {
            return Err(format!(
                "reads the node {}, which isn't of the pin's net {net}",
                weight.node
            ));
        }
        if !(weight.weight >= 0.0 && weight.weight.is_finite()) {
            return Err(format!(
                "has a weight of {} on the node {}, which isn't a number at least 0",
                weight.weight, weight.node
            ));
        }
        sum += weight.weight;
    }
    if weights.is_empty() || (sum - 1.0).abs() > WEIGHTS_SUM {
        return Err(format!("has weights that sum to {sum}, not 1"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "pins_tests.rs"]
mod tests;
