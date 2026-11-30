// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The MIM capacitors and resistors that a layout draws turned a quarter, and
//! what LVS and the extraction make of them, which dummies.rs and the extraction
//! call, and turned.py its `by_module` through ledare.layout._core
//! (proposals/done/layout_in_rust.md, step 3; decisions/layout_library.md, "A
//! cell records each MIM capacitor and resistor that it turns a quarter, ...";
//! turned.py's docstring says why each is read so).
//!
//! The corners are the Python's: of cells of one name, the last is read, at
//! the first's place where it is listed; a turn's quarters are Python's
//! floor division and modulo of its degrees, so a turn of -90 is 270 and
//! one of 45 none; the extraction's capacitors are found by their cards'
//! names, so a card that shares a swapped card's name is swapped too, and
//! one of no capacitor class's cell is then refused by its cell. Where the
//! Python's ints would grow past 64 bits, a box past them is refused, and a
//! cell that places itself, which Python's recursion would refuse, is
//! refused at once; a hierarchy of any depth is walked on a stack of the
//! walk's own, where the Python's recursion ended past its limit.

use cell_rust_proto::ledare::{Cell, Geometry, Library, Placement, Rect, cell};
use circuit_rust_proto::ledare::{Module, device, module};
use pdk_rust_proto::ledare::Pdk;
use std::collections::{BTreeSet, HashMap, HashSet};

/// A rectangle in nm, (x0, y0, x1, y1).
pub type Box4 = (i64, i64, i64, i64);

/// What `standing` refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A plate placed past 64 bits, which no layout's is: the box's corners
    /// as Python's ints would have held them.
    Overflow(String),
    /// A cell that places itself, at any depth, by its name: Python's
    /// recursion would have ended in a RecursionError.
    Cycle(String),
}

/// The devices that each cell turns a quarter in its own frame, by the
/// module that the cell lays out, in the order that Python's dict of them
/// holds: `cells` each a cell's name and, where it has geometry, the
/// devices of its turned records. The cells that turn none are left out;
/// of cells of one name that turn some, the last's devices are kept, at
/// the first's place.
pub fn by_module(cells: &[(&str, Option<Vec<&str>>)]) -> Vec<(String, BTreeSet<String>)> {
    let mut found: Vec<(String, BTreeSet<String>)> = Vec::new();
    for (name, devices) in cells {
        let Some(devices) = devices.as_ref().filter(|d| !d.is_empty()) else {
            continue;
        };
        let devices: BTreeSet<String> = devices.iter().map(|d| (*d).to_owned()).collect();
        match found.iter_mut().find(|(known, _)| known == name) {
            Some((_, held)) => *held = devices,
            None => found.push(((*name).to_owned(), devices)),
        }
    }
    found
}

/// The top plates of the MIM capacitors' units of `library`'s top cell and
/// of the cells placed in it, at any depth, that stand turned a quarter in
/// the top cell's frame, there, sorted, each once: each plate, a shape of a
/// capacitor class's plate layer of `pdk`, that its own cell turns a
/// quarter (its record's `plates`) or not, and that the placements from the
/// top down to that cell turn a quarter more, an odd number of quarter
/// turns in all; a mirror swaps no width for a length.
pub fn standing(library: &Library, pdk: &Pdk) -> Result<Vec<Box4>, Refusal> {
    let cells: HashMap<&str, &Cell> = (library.cells.iter())
        .map(|c| (c.name.as_str(), c))
        .collect();
    let layers: HashSet<&str> = (pdk.layout.capacitors.iter())
        .map(|c| c.plate.as_str())
        .collect();
    let mut walk = Walk {
        cells: &cells,
        layers: &layers,
        frames: Vec::new(),
        chain: Vec::new(),
        path: HashSet::new(),
        found: BTreeSet::new(),
    };
    walk.enter(&library.top, false)?;
    // Depth first, as the Python's recursion walked: a cell's own plates,
    // then each of its placements' cells in turn, on a stack of their own,
    // so that no depth of a hierarchy exhausts the thread's.
    while let Some(frame) = walk.frames.last_mut() {
        let Some(placement) = frame.geometry.placements.get(frame.next) else {
            let done = walk.frames.pop().expect("a frame is on the stack");
            walk.path.remove(done.name);
            if !walk.frames.is_empty() {
                walk.chain.pop();
            }
            continue;
        };
        frame.next += 1;
        let turns = placement.rotation.rem_euclid(180) == 90;
        let quarter = frame.quarter != turns;
        walk.chain.push(placement);
        if !walk.enter(&placement.cell, quarter)? {
            walk.chain.pop();
        }
    }
    Ok(walk.found.into_iter().collect())
}

/// A cell being walked: its name and geometry, whether the placements from
/// the top down to it turn it a quarter, and its next placement to walk.
struct Frame<'a> {
    name: &'a str,
    geometry: &'a Geometry,
    quarter: bool,
    next: usize,
}

/// `standing`'s walk of the library's hierarchy: the cells by name, the
/// plate layers, the cells being walked from the top down (`frames`, their
/// names `path`, in which a cell may not stand again), the placements from
/// the top down to the innermost of them (`chain`), and the plates found.
struct Walk<'a, 'b> {
    cells: &'b HashMap<&'a str, &'a Cell>,
    layers: &'b HashSet<&'a str>,
    frames: Vec<Frame<'a>>,
    chain: Vec<&'a Placement>,
    path: HashSet<&'a str>,
    found: BTreeSet<Box4>,
}

impl<'a> Walk<'a, '_> {
    /// Cell `name`, which `chain` places, turned a quarter there where
    /// `quarter` says: its plates that stand turned added to `found`, and
    /// its frame pushed, to walk its placements next; false for a cell
    /// that the library hasn't or that has no geometry, which holds none.
    fn enter(&mut self, name: &'a str, quarter: bool) -> Result<bool, Refusal> {
        let Some(Some(cell::Body::Geometry(geometry))) = self.cells.get(name).map(|c| &c.body)
        else {
            return Ok(false);
        };
        if self.path.contains(name) {
            return Err(Refusal::Cycle(name.to_owned()));
        }
        let own: HashSet<Box4> = (geometry.turned.iter())
            .flat_map(|t| t.plates.iter().map(rect_box))
            .collect();
        for shape in &geometry.shapes {
            let box4 = rect_box(&shape.rect);
            if self.layers.contains(shape.layer.as_str()) && own.contains(&box4) != quarter {
                self.found.insert(placed(box4, &self.chain)?);
            }
        }
        self.path.insert(name);
        self.frames.push(Frame {
            name,
            geometry,
            quarter,
            next: 0,
        });
        Ok(true)
    }
}

fn rect_box(rect: &Rect) -> Box4 {
    (rect.x0, rect.y0, rect.x1, rect.y1)
}

/// `box4` in the frame of the cell above the outermost of `placements`,
/// given from the outermost down, each from the innermost up mirrored about
/// x where it mirrors, turned counterclockwise and moved, as a GDS reference
/// places a cell; past 64 bits, refused.
fn placed(box4: Box4, placements: &[&Placement]) -> Result<Box4, Refusal> {
    let mut corners = [
        (i128::from(box4.0), i128::from(box4.1)),
        (i128::from(box4.2), i128::from(box4.3)),
    ];
    for p in placements.iter().rev() {
        for corner in &mut corners {
            let (mut x, mut y) = *corner;
            if p.mirror {
                y = -y;
            }
            for _ in 0..p.rotation.div_euclid(90).rem_euclid(4) {
                (x, y) = (-y, x);
            }
            *corner = (x + i128::from(p.x), y + i128::from(p.y));
        }
    }
    let [(ax, ay), (bx, by)] = corners;
    let found = (ax.min(bx), ay.min(by), ax.max(bx), ay.max(by));
    let narrow = |v: i128| i64::try_from(v).ok();
    match (
        narrow(found.0),
        narrow(found.1),
        narrow(found.2),
        narrow(found.3),
    ) {
        (Some(x0), Some(y0), Some(x1), Some(y1)) => Ok((x0, y0, x1, y1)),
        _ => Err(Refusal::Overflow(format!(
            "({}, {}, {}, {})",
            found.0, found.1, found.2, found.3
        ))),
    }
}

/// The places among `module`'s devices of its MIM capacitors that `turned`
/// names, whose width and length `swap` swaps.
pub fn swapped(module: &Module, turned: &[&str]) -> Vec<usize> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Vec::new();
    };
    (netlist.devices.iter().enumerate())
        .filter(|(_, d)| {
            matches!(d.kind, Some(device::Kind::PdkCapacitor(_)))
                && turned.contains(&d.name.as_str())
        })
        .map(|(i, _)| i)
        .collect()
}

/// `module`, in place, with the width and the length of each of its MIM
/// capacitors that `turned` names swapped, as Magic reads one that its cell
/// turns a quarter; a module whose body is no netlist has none.
pub fn swap(module: &mut Module, turned: &[&str]) {
    let places = swapped(module, turned);
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        return;
    };
    for i in places {
        if let Some(device::Kind::PdkCapacitor(c)) = &mut netlist.devices[i].kind {
            std::mem::swap(&mut c.width_nm, &mut c.length_nm);
        }
    }
}

/// A card of a flat extracted netlist, as `intended` reads it: its name,
/// its cell (an X card's) or model, and its words.
pub struct Card<'a> {
    pub name: &'a str,
    pub cell: &'a str,
    pub words: &'a [&'a str],
}

/// What `intended` refuses: Python's KeyError of the key that it looked
/// up, a capacitor class's cell or a parameter's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingKey(pub String);

/// The words of each of `cards`, a flat extracted netlist's, with the
/// width and the length of each MIM capacitor whose unit stands turned a
/// quarter swapped back to its schematic's, or None for a card kept as it
/// is; None for all where none is swapped. A capacitor is a card of a
/// capacitor class's cell of `pdk`, or the cell that Magic extracts it as,
/// whose point (`points`, by the card's name, in nm, a corner of its top
/// plate) is on one of `plates`, edges included; every card of a swapped
/// one's name is swapped. Its width's and its length's words, as the
/// class's `SpiceGeometry` names them, take each other's values, the last
/// of a name where the card gives it twice.
pub fn intended(
    cards: &[Card<'_>],
    pdk: &Pdk,
    points: &[(&str, (i64, i64))],
    plates: &[Box4],
) -> Result<Option<Vec<Option<Vec<String>>>>, MissingKey> {
    let mut classes: HashMap<&str, (&str, &str)> = HashMap::new();
    for c in &pdk.capacitor_classes {
        let geometry = (c.spice.width.as_str(), c.spice.length.as_str());
        classes.insert(c.cell.as_str(), geometry);
        if !c.extracted_cell.is_empty() {
            classes.insert(c.extracted_cell.as_str(), geometry);
        }
    }
    let points: HashMap<&str, (i64, i64)> = points.iter().copied().collect();
    let on = |name: &str| {
        points.get(name).is_some_and(|&(px, py)| {
            (plates.iter()).any(|&(x0, y0, x1, y1)| x0 <= px && px <= x1 && y0 <= py && py <= y1)
        })
    };
    let swapped: HashSet<&str> = (cards.iter())
        .filter(|card| classes.contains_key(card.cell) && on(card.name))
        .map(|card| card.name)
        .collect();
    if swapped.is_empty() {
        return Ok(None);
    }
    let mut found = Vec::with_capacity(cards.len());
    for card in cards {
        if !swapped.contains(card.name) {
            found.push(None);
            continue;
        }
        let Some(&(width_name, length_name)) = classes.get(card.cell) else {
            return Err(MissingKey(card.cell.to_owned()));
        };
        let mut given: HashMap<&str, &str> = HashMap::new();
        for word in card.words {
            if let Some((name, value)) = word.split_once('=') {
                given.insert(name, value);
            }
        }
        let width = *given
            .get(width_name)
            .ok_or_else(|| MissingKey(width_name.to_owned()))?;
        let length = *given
            .get(length_name)
            .ok_or_else(|| MissingKey(length_name.to_owned()))?;
        let words = (card.words.iter())
            .map(|word| match word.split_once('=') {
                Some((name, _)) if name == width_name => format!("{name}={length}"),
                Some((name, _)) if name == length_name => format!("{name}={width}"),
                _ => (*word).to_owned(),
            })
            .collect();
        found.push(Some(words));
    }
    Ok(Some(found))
}

#[cfg(test)]
#[path = "turned_tests.rs"]
mod tests;
