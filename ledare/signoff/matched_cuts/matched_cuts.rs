//! The matched cuts' geometry (proposals/layout_in_rust.md, step 15e): the
//! cuts of a cell's matched transistors and resistors, from what their
//! contacts land on up their straps to their first vias, and how far each
//! conductor that the PDK names encloses a cut, which the sign-off program's
//! cells (`signoff_cells::Cells`, signoff/cells/matched.rs) ask and order,
//! name and word.
//!
//! The caller gives the cell's shapes, flat, by layer (`Layers`), each net as
//! the cells' tree's `Nets` name it, read of the cells' message, and, in their
//! order, the channels of the matched fingers and the heads of the matched
//! resistors' strips, which `strips` finds. A finger's lands, the diffusion
//! and the poly of its gates, are found by the crate `meeting`'s sweep, and
//! the cuts and conductors on a shape by an index of each layer's shapes of a
//! net (the crate `cut_connections`' `Index`, the Python's `_Near`), so that a
//! cell of many devices and shapes costs their counts, not their product
//! (`each_finger_reads_the_shapes_beside_it`,
//! `each_strip_reads_its_own_heads`, `each_cut_reads_the_metal_near_it`).
//!
//! Names are bytes, which the caller gives as the message's text, protobuf's
//! UTF-8, compared as their bytes. (Before step 15j the Python,
//! matched_cuts.py, called the crate too, its text crossing as
//! "surrogatepass" wrote it, which is why names are bytes.)

use std::collections::{BTreeSet, HashMap, HashSet};

use cut_connections::Index;
use geometry::Rect;

/// How far past a cut's side its enclosure is measured, in nm
/// (the Python's `REACH_NM`).
pub const REACH_NM: i64 = 1000;

/// A name, a layer's or a net's, as its bytes, which the program's cells
/// give as the message's text, protobuf's UTF-8.
pub type Text = Vec<u8>;

/// The cell's shapes, flat, by layer, each with its net, empty for none,
/// in the order of `Cell.flat`.
#[derive(Clone, Debug, Default)]
pub struct Layers {
    pub by_layer: HashMap<Text, Vec<(Rect, Text)>>,
}

impl Layers {
    fn of(&self, layer: &[u8]) -> &[(Rect, Text)] {
        self.by_layer.get(layer).map_or(&[], Vec::as_slice)
    }
}

/// A layer's shapes of one net, in their order, by the squares of a grid
/// that they touch (the Python's `_Near`), and by the conductor that they
/// make, touching, transitively (`_Joined`).
struct Net {
    rects: Vec<Rect>,
    index: Index,
}

impl Net {
    fn new(rects: Vec<Rect>) -> Net {
        let index = Index::new(&rects);
        Net { rects, index }
    }

    /// The shapes that touch or overlap `r`, by index, in order.
    fn touching(&self, r: &Rect) -> Vec<usize> {
        self.index
            .near(r)
            .into_iter()
            .filter(|&i| {
                count();
                self.rects[i].touches(r)
            })
            .collect()
    }
}

/// A layer's shapes by net, each net's in their order.
fn by_net(shapes: &[(Rect, Text)]) -> HashMap<Text, Vec<Rect>> {
    let mut found: HashMap<Text, Vec<Rect>> = HashMap::new();
    for (r, net) in shapes {
        found.entry(net.clone()).or_default().push(*r);
    }
    found
}

/// Each layer's shapes of each net: a layer grouped by net once, where it
/// is first asked for, and a net's shapes indexed where they are first
/// asked for, so that a query of one net builds no other's index
/// (`each_query_reads_its_own_net`).
#[derive(Default)]
struct Nets {
    grouped: HashMap<Text, HashMap<Text, Vec<Rect>>>,
    indexed: HashMap<(Text, Text), Net>,
}

impl Nets {
    fn of(&mut self, layers: &Layers, layer: &[u8], net: &[u8]) -> &Net {
        let key = (layer.to_vec(), net.to_vec());
        if !self.indexed.contains_key(&key) {
            let grouped = self.grouped.entry(layer.to_vec()).or_insert_with(|| {
                let shapes = layers.of(layer);
                counted(shapes.len());
                by_net(shapes)
            });
            let rects = grouped.remove(net).unwrap_or_default();
            counted(rects.len());
            self.indexed.insert(key.clone(), Net::new(rects));
        }
        &self.indexed[&key]
    }
}

/// A cut layer as the climb reads it: its name, the conductors below it,
/// and the one above.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutLayer {
    pub name: Text,
    pub below: Vec<Text>,
    pub above: Text,
}

/// A cut of a matched device: its layer, place and net, and the devices
/// whose metal it serves, by their places among the lands, the first the
/// one that its item names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub layer: Text,
    pub rect: Rect,
    pub net: Text,
    pub owners: Vec<usize>,
}

/// A net's shapes of the straps' top, each's conductor by its first shape,
/// and each conductor's shapes, in order (the Python's `_Joined`).
type Joined = (Net, Vec<usize>, HashMap<usize, Vec<usize>>);

/// A cut found by the climb: its net, and its devices, in the order that
/// they reach it, and as a set.
type Found = (Text, Vec<usize>, HashSet<usize>);

/// A shape that a device's cuts land on: its layer, place and net.
pub type Land = (Text, Rect, Text);

/// Each finger's lands, of its channel: the diffusion with a net that
/// touches it and doesn't overlap it, then the poly of its gates, every
/// shape with a net of a piece of poly over it, each in its layer's order.
fn finger_lands(channels: &[Rect], layers: &Layers) -> Vec<Vec<Land>> {
    let diff = layers.of(b"diff");
    let poly = layers.of(b"poly");
    let poly_rects: Vec<Rect> = poly.iter().map(|(r, _)| *r).collect();
    // `pieces` reads a net by its own id, as it compares nets alone.
    let mut ids: HashMap<&[u8], String> = HashMap::new();
    let poly_ids: Vec<String> = poly
        .iter()
        .map(|(_, net)| {
            if net.is_empty() {
                return String::new();
            }
            let next = ids.len().to_string();
            ids.entry(net.as_slice()).or_insert(next).clone()
        })
        .collect();
    let poly_nets: Vec<&str> = poly_ids.iter().map(String::as_str).collect();
    let pieces = cut_connections::pieces(&poly_rects, &poly_nets);
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &piece) in pieces.iter().enumerate() {
        if !poly[i].1.is_empty() {
            members.entry(piece).or_default().push(i);
        }
    }
    let diff_rects: Vec<Rect> = diff.iter().map(|(r, _)| *r).collect();
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); channels.len()];
    counted(meeting::each(channels, &diff_rects, 0, |f, k| {
        counted(1);
        let (r, net) = &diff[k];
        let c = &channels[f];
        if !net.is_empty() && r.touches(c) && !r.overlaps(c) {
            beside[f].push(k);
        }
    }));
    let mut over: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); channels.len()];
    counted(meeting::each(channels, &poly_rects, 0, |f, k| {
        counted(1);
        if !poly[k].1.is_empty() && poly[k].0.overlaps(&channels[f]) {
            over[f].insert(pieces[k]);
        }
    }));
    beside
        .into_iter()
        .zip(over)
        .map(|(mut beside, gates)| {
            beside.sort_unstable();
            let mut own: Vec<Land> = beside
                .into_iter()
                .map(|k| (b"diff".to_vec(), diff[k].0, diff[k].1.clone()))
                .collect();
            let mut gate_shapes: Vec<usize> = gates
                .iter()
                .flat_map(|piece| members[piece].iter().copied())
                .collect();
            gate_shapes.sort_unstable();
            own.extend(
                gate_shapes
                    .into_iter()
                    .map(|k| (b"poly".to_vec(), poly[k].0, poly[k].1.clone())),
            );
            own
        })
        .collect()
}

/// The cuts of the matched devices, of `channels`, the matched fingers' in
/// their order, then `resistors`, each matched resistor's heads in theirs:
/// each cut once, by its layer and place, with its net and every device
/// whose metal it serves, in the order of the lands; from what a device's
/// contacts land on, through the cuts of `cut_layers` and the conductors
/// over them up to `straps`, to the first vias on `top`'s shapes that its
/// net's `top` there joins (the Python's `_cuts`).
pub fn cuts(
    channels: &[Rect],
    resistors: &[Vec<Land>],
    devices: &[usize],
    layers: &Layers,
    cut_layers: &[CutLayer],
    straps: &[Text],
    top: &[u8],
) -> Vec<Cut> {
    let mut lands = finger_lands(channels, layers);
    lands.extend(resistors.iter().cloned());
    let mut nets = Nets::default();
    // The top's shapes of each net by the conductor that they make.
    let mut joined: HashMap<Text, Joined> = HashMap::new();
    for (net, rects) in by_net(layers.of(top)) {
        if !net.is_empty() {
            let mut group = vec![0; rects.len()];
            let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
            for g in geometry::regions(&rects) {
                for &i in &g {
                    group[i] = g[0];
                }
                members.insert(g[0], g);
            }
            joined.insert(net, (Net::new(rects), group, members));
        }
    }
    let mut order: Vec<(Text, Rect)> = Vec::new();
    let mut found: HashMap<(Text, Rect), Found> = HashMap::new();
    for (land, start) in lands.iter().enumerate() {
        // The land's device, as each of a device's fingers is a land.
        let device = devices[land];
        let mut landing: Vec<(Text, Rect, Text, bool)> = start
            .iter()
            .map(|(layer, rect, net)| (layer.clone(), *rect, net.clone(), false))
            .collect();
        let mut seen: HashSet<(Text, Rect)> = HashSet::new();
        let mut taken: HashSet<(Text, usize)> = HashSet::new();
        while !landing.is_empty() {
            let mut climbing = Vec::new();
            for (layer, rect, net, last) in &landing {
                for cut_layer in cut_layers {
                    if !cut_layer.below.contains(layer) {
                        continue;
                    }
                    let on: Vec<Rect> = {
                        let held = nets.of(layers, &cut_layer.name, net);
                        held.touching(rect)
                            .into_iter()
                            .map(|i| held.rects[i])
                            .filter(|c| c.overlaps(rect))
                            .collect()
                    };
                    for cut in on {
                        let key = (cut_layer.name.clone(), cut);
                        if !seen.insert(key.clone()) {
                            continue;
                        }
                        let (_, owners, held) = found.entry(key.clone()).or_insert_with(|| {
                            order.push(key.clone());
                            (net.clone(), Vec::new(), HashSet::new())
                        });
                        if held.insert(device) {
                            owners.push(device);
                        }
                        if *last {
                            continue;
                        }
                        let above = &cut_layer.above;
                        if straps.contains(above) {
                            let held = nets.of(layers, above, net);
                            climbing.extend(
                                held.touching(&cut)
                                    .into_iter()
                                    .map(|i| held.rects[i])
                                    .filter(|r| r.overlaps(&cut))
                                    .map(|r| (above.clone(), r, net.clone(), false)),
                            );
                        } else if above.as_slice() == top
                            && let Some((held, group, members)) = joined.get(net)
                        {
                            let new: BTreeSet<usize> = held
                                .touching(&cut)
                                .into_iter()
                                .filter(|&i| held.rects[i].overlaps(&cut))
                                .map(|i| group[i])
                                .filter(|g| !taken.contains(&(net.clone(), *g)))
                                .collect();
                            let mut shapes: Vec<usize> = Vec::new();
                            for g in &new {
                                taken.insert((net.clone(), *g));
                                shapes.extend(&members[g]);
                            }
                            shapes.sort_unstable();
                            climbing.extend(
                                shapes
                                    .into_iter()
                                    .map(|i| (above.clone(), held.rects[i], net.clone(), true)),
                            );
                        }
                    }
                }
            }
            landing = climbing;
        }
    }
    order
        .into_iter()
        .map(|key| {
            let (net, owners, _) = found.remove(&key).expect("each found once");
            Cut {
                layer: key.0,
                rect: key.1,
                net,
                owners,
            }
        })
        .collect()
}

/// A matched resistor's strips as `strips` finds them: how many, and the
/// heads of each, by their places among the cell's shapes, in order.
pub type Strips = (usize, Vec<usize>);

/// Of each query, a matched resistor of a placed cell, its strips among
/// that cell's `drawn` shapes, each its layer, place and net: a body of
/// its `body` layer without a net, whose heads, the shapes of its `head`
/// layer with a net that touch it, are on the query's `nets` and no
/// others (the Python's `_resistor_heads`). A body's heads are found
/// by the sweep, and the bodies by their heads' nets.
pub fn strips(drawn: &[Vec<Land>], queries: &[(usize, Text, Text, Vec<Text>)]) -> Vec<Strips> {
    // Each cell's bodies of a layer, with heads of a layer, by their heads'
    // nets: the bodies in order, each with its heads.
    type Bodies = HashMap<BTreeSet<Text>, Vec<(usize, Vec<usize>)>>;
    let mut by_cell: HashMap<(usize, Text, Text), Bodies> = HashMap::new();
    let mut out = Vec::new();
    for (cell, body, head, nets) in queries {
        let key = (*cell, body.clone(), head.clone());
        let bodies = by_cell.entry(key).or_insert_with(|| {
            let shapes = &drawn[*cell];
            let bodies: Vec<usize> = (0..shapes.len())
                .filter(|&k| shapes[k].0 == *body && shapes[k].2.is_empty())
                .collect();
            let heads: Vec<usize> = (0..shapes.len())
                .filter(|&k| shapes[k].0 == *head && !shapes[k].2.is_empty())
                .collect();
            let body_rects: Vec<Rect> = bodies.iter().map(|&k| shapes[k].1).collect();
            let head_rects: Vec<Rect> = heads.iter().map(|&k| shapes[k].1).collect();
            let mut touching: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
            counted(meeting::each(&body_rects, &head_rects, 0, |b, h| {
                counted(1);
                if head_rects[h].touches(&body_rects[b]) {
                    touching[b].push(heads[h]);
                }
            }));
            let mut by_nets: Bodies = HashMap::new();
            for (b, mut on) in touching.into_iter().enumerate() {
                on.sort_unstable();
                let nets: BTreeSet<Text> = on.iter().map(|&k| shapes[k].2.clone()).collect();
                by_nets.entry(nets).or_default().push((bodies[b], on));
            }
            by_nets
        });
        let wanted: BTreeSet<Text> = nets.iter().cloned().collect();
        looked();
        let matching = bodies.get(&wanted).map_or(&[][..], Vec::as_slice);
        let heads: Vec<usize> = matching
            .iter()
            .flat_map(|(_, on)| on.iter().copied())
            .collect();
        out.push((matching.len(), heads));
    }
    out
}

/// How far `shapes`, one conductor's of the cut's net, enclose `cut` on
/// every side, in nm: the least, over its four sides, of how far they reach
/// past the side along its whole length; -1 where they don't cover the cut
/// (the Python's `enclosure`).
pub fn enclosure(cut: &Rect, shapes: &[Rect]) -> i64 {
    let covered =
        |r: &Rect| geometry::covered::<()>(r, shapes.iter().map(|s| Ok(*s))).unwrap_or(false);
    if !covered(cut) {
        return -1;
    }
    let [x0, y0, x1, y1] = [cut.x0, cut.y0, cut.x1, cut.y1].map(i128::from);
    let mut least: Option<i128> = None;
    for side in 0..4 {
        let mut ends: Vec<i128> = shapes
            .iter()
            .map(|r| match side {
                0 => x0 - i128::from(r.x0),
                1 => i128::from(r.x1) - x1,
                2 => y0 - i128::from(r.y0),
                _ => i128::from(r.y1) - y1,
            })
            .filter(|&e| e > 0)
            .collect();
        ends.sort_unstable();
        ends.dedup();
        let mut reach = 0i128;
        for d in ends {
            let strip = match side {
                0 => (x0 - d, y0, x0, y1),
                1 => (x1, y0, x1 + d, y1),
                2 => (x0, y0 - d, x1, y0),
                _ => (x0, y1, x1, y1 + d),
            };
            // A strip within the shapes' reach holds 64 bits, as they do.
            let narrow = |v: i128| i64::try_from(v).expect("within a shape's reach");
            let strip = Rect {
                x0: narrow(strip.0),
                y0: narrow(strip.1),
                x1: narrow(strip.2),
                y1: narrow(strip.3),
            };
            if !covered(&strip) {
                break;
            }
            reach = d;
        }
        least = Some(least.map_or(reach, |l: i128| l.min(reach)));
    }
    i64::try_from(least.unwrap_or(0)).unwrap_or(i64::MAX)
}

/// The cell's shapes by layer, to ask how a conductor encloses a cut,
/// each net's shapes indexed where they are first asked for.
pub struct Enclosures {
    layers: Layers,
    nets: Nets,
}

impl Enclosures {
    pub fn new(layers: Layers) -> Enclosures {
        Enclosures {
            layers,
            nets: Nets::default(),
        }
    }

    /// How `layer`'s shapes of `net` near `cut`, by `REACH_NM` past it,
    /// enclose it: those that touch its reach where `touching`, as the
    /// findings read them, else those that overlap it, as the judgements do;
    /// None where the reach passes 64 bits, which the Python's `grown`
    /// refused, of the judgements only where a shape of the net was held to
    /// it.
    pub fn enclosure(
        &mut self,
        cut: &Rect,
        net: &[u8],
        layer: &[u8],
        touching: bool,
    ) -> Option<i64> {
        let held = self.nets.of(&self.layers, layer, net);
        // The judgements' Python grew the cut only to hold a shape of its
        // net to it.
        if !touching && held.rects.is_empty() {
            return Some(enclosure(cut, &[]));
        }
        let reach = cut.checked_grown(REACH_NM, REACH_NM)?.ok()?;
        let near: Vec<Rect> = held
            .touching(&reach)
            .into_iter()
            .map(|i| held.rects[i])
            .filter(|r| touching || r.overlaps(&reach))
            .collect();
        Some(enclosure(cut, &near))
    }
}

#[cfg(test)]
thread_local! {
    /// How many shapes the check has held to a device, a cut or a body, and
    /// the sweeps' steps, for the count tests; and how many strips' lookups
    /// it made, for `each_strip_reads_its_own_heads`.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count() {
    counted(1);
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

fn looked() {
    #[cfg(test)]
    LOOKED.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "matched_cuts_tests.rs"]
mod tests;
