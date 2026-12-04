// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where each device of a block lets its terminals' currents into its
//! cell's nets (entering.py's `inlets_of`), found once, as the Python found
//! it, in its order (proposals/done/layout_in_rust.md, step 16g): a MOSFET's by
//! its fingers, at their sources and drains, at the poly over their
//! channels and at the tap of its bulk's net nearest each; a resistor's by
//! its strips, at their heads, and its body's at the tap nearest each; a
//! capacitor's by its plates, where they face each other; a diode's at its
//! diffusion and the tap that ties its substrate or well. It reads what the
//! Python read (`Read`): the flat cell's shapes, each on its net as the top
//! names it, and their paths; the cells placed; the devices' terminals'
//! nets; the fingers; the PDK's layout rules and classes. What the Python
//! refused it refuses as the Python did, at its point, with its words
//! (`Refused`).

use std::collections::{BTreeMap, HashMap};

use std::hash::Hash;

use buffa::Enumeration;
use circuit_rust_proto::ledare::{
    Device, Module, Package, PdkCapacitor, PdkDiode, PdkResistor, device, module,
};
use geometry::Rect;
use pdk_rust_proto::ledare::{LayoutRules, diode_class::Junction};

use crate::{Amount, Raised, Shape, regions};

/// A face of a plate where a current enters it: its key, the plate's shape
/// by its index among the cell's flat shapes, its layer and where it faces
/// the other plate (shapes.py's `Face`).
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub key: i64,
    pub plate: usize,
    pub layer: String,
    pub rect: Rect,
}

/// A terminal's share of a region: the device by its flat name, the
/// terminal, the region's key, and the part of the parts that enters it,
/// each an int or a float as the Python's was.
#[derive(Clone, Debug, PartialEq)]
pub struct Inlet {
    pub device: String,
    pub terminal: String,
    pub region: i64,
    pub part: Amount,
    pub parts: Amount,
}

/// entering.py's `Inlets`, as the Python built it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inlets {
    pub inlets: Vec<Inlet>,
    /// Each device's kind by its flat name, in the order first named, its
    /// last kind of a name; None of a device of no kind.
    pub kinds: Vec<(String, Option<&'static str>)>,
    /// Each resistor's, capacitor's and diode's words, by its flat name, in
    /// the order first named, its last words of a name.
    pub passives: Vec<(String, String)>,
    pub drawn: Vec<String>,
    pub faces: Vec<Face>,
    pub entries: Vec<Rect>,
    pub held: Vec<i64>,
}

/// A finger of a MOSFET, as fingers.py's `Finger` gives what the inlets
/// read of it: the path of the cell that draws it, its device, its
/// channel, its source's and its drain's diffusions by their indices among
/// the flat cell's shapes, and whether it is a dummy.
#[derive(Clone, Debug, PartialEq)]
pub struct Finger {
    pub path: String,
    pub device: String,
    pub channel: Rect,
    pub source_diffusion: usize,
    pub drain_diffusion: usize,
    pub dummy: bool,
}

/// What entering.py's `inlets_of` read, at its point, of its `Flat`, its
/// circuit and its `Tech`.
pub struct Read<'a> {
    /// The flat cell's shapes (`Flat.cell`), each on its net as the top
    /// names it, and the path of each (`Flat.paths`).
    pub shapes: &'a [Shape],
    pub paths: &'a [String],
    /// The first shape whose layer or net isn't text, which the Python
    /// first read as text where it found the resistors' strips: the names
    /// before it hold, as no step before that compares them but by
    /// equality.
    pub unread: Option<usize>,
    /// The cells placed, at every level, by path, each its cell's name
    /// (`Flat.hierarchy.walk`).
    pub walk: &'a [(String, String)],
    pub package: &'a Package,
    /// The net, as the top names it, of each terminal of each MOSFET (its
    /// bulk), resistor, capacitor and diode of each placed cell's module,
    /// by the cell's path and the net as its module names it
    /// (`Flat.nets`).
    pub ends: &'a HashMap<(String, String), String>,
    /// The fingers (fingers.py's `fingers`), or None where finding them
    /// raised, which the Python raised where it found them.
    pub fingers: Option<&'a [Finger]>,
    /// The PDK's layout rules (`Tech.rules`), each resistor class's name and
    /// whether its model holds its heads, and each diode class's cell and
    /// junction, of its descriptor.
    pub rules: &'a LayoutRules,
    pub holds: &'a [(String, bool)],
    pub junctions: &'a [(String, i32)],
}

/// What `inlets_of` refused: what the Python raised itself (`Raised`); the
/// error of reading the first shape whose layer or net isn't text
/// (`Read::unread`); or the fingers' error (`Read::fingers`), each where
/// the Python raised it.
#[derive(Debug, PartialEq)]
pub enum Refused {
    Raised(Raised),
    Unread,
    Fingers,
}

impl From<Raised> for Refused {
    fn from(raised: Raised) -> Self {
        Refused::Raised(raised)
    }
}

/// Which net of the top a terminal's `net` of the cell at `path` is, as
/// `Flat.nets` names it; "" for none.
fn top_net(ends: &HashMap<(String, String), String>, path: &str, net: &str) -> String {
    if net.is_empty() {
        return String::new();
    }
    match ends.get(&(path.to_string(), net.to_string())) {
        Some(found) => found.clone(),
        // inlets.py gives every terminal's; a caller of its own that gives
        // none, `Nets`' name of a net it doesn't map.
        None if path.is_empty() => net.to_string(),
        None => format!("{path}/{net}"),
    }
}

/// The poly with a net that a gate's current enters: of the shapes that
/// overlap a channel, the first by index, as the Python's `Index` found it.
/// Each shape is held in the squares that it overlaps of the finest of
/// grids, each `SCALE` times coarser than the one before, in which it
/// overlaps no more than `WIDE`: the Python's index held a shape in each of
/// its squares of one grid, however many, and a list read whole would read
/// every wide shape for each channel.
#[derive(Default)]
struct Gates {
    levels: Vec<HashMap<(i128, i128), Vec<usize>>>,
}

/// The side of a square of `Gates`' finest grid, as the old indexing.py's.
const SQUARE: i128 = 2000;

/// How much coarser each of `Gates`' grids is than the one before.
const SCALE: i128 = 8;

/// The most squares of its grid that `Gates` holds a shape in.
const WIDE: i128 = 64;

/// The squares of a grid of `side` that `rect` overlaps, its columns' and
/// its rows' first and last, and how many.
fn squares(rect: &Rect, side: i128) -> ((i128, i128), (i128, i128), i128) {
    let at = |v: i64| i128::from(v).div_euclid(side);
    let (x0, x1, y0, y1) = (at(rect.x0), at(rect.x1), at(rect.y0), at(rect.y1));
    ((x0, x1), (y0, y1), (x1 - x0 + 1) * (y1 - y0 + 1))
}

/// The side of the squares of `Gates`' grid `level`.
fn side(level: usize) -> i128 {
    // 2000 nm times 8^21 is past any 64-bit coordinate's span, where every
    // shape is in no more than four squares.
    SQUARE * SCALE.pow(level.min(21) as u32)
}

impl Gates {
    fn add(&mut self, k: usize, rect: &Rect) {
        let mut level = 0;
        while squares(rect, side(level)).2 > WIDE && level < 21 {
            level += 1;
        }
        if self.levels.len() <= level {
            self.levels.resize_with(level + 1, HashMap::new);
        }
        let ((x0, x1), (y0, y1), _) = squares(rect, side(level));
        for i in x0..=x1 {
            for j in y0..=y1 {
                self.levels[level].entry((i, j)).or_default().push(k);
            }
        }
    }

    /// The first of the shapes that overlap `channel`, by index: of each
    /// grid, those in its squares, or, where it overlaps more squares than
    /// the grid holds, those in each square held within it.
    fn first_over(&self, channel: &Rect, shapes: &[Shape]) -> Option<usize> {
        let mut found: Option<usize> = None;
        for (level, held) in self.levels.iter().enumerate() {
            let ((x0, x1), (y0, y1), count) = squares(channel, side(level));
            let mut take = |ks: &Vec<usize>| {
                for &k in ks {
                    if found.is_none_or(|f| k < f) && shapes[k].rect.overlaps(channel) {
                        found = Some(k);
                    }
                }
            };
            if count > held.len() as i128 {
                for ((i, j), ks) in held {
                    if (x0..=x1).contains(i) && (y0..=y1).contains(j) {
                        take(ks);
                    }
                }
            } else {
                for i in x0..=x1 {
                    for j in y0..=y1 {
                        if let Some(ks) = held.get(&(i, j)) {
                            take(ks);
                        }
                    }
                }
            }
        }
        found
    }
}

/// The name of a device's kind, as circuit/devices.py's `which` gives it.
fn kind_of(d: &Device) -> Option<&'static str> {
    Some(match d.kind.as_ref()? {
        device::Kind::Mosfet(_) => "mosfet",
        device::Kind::PdkResistor(_) => "pdk_resistor",
        device::Kind::PdkCapacitor(_) => "pdk_capacitor",
        device::Kind::PdkDiode(_) => "pdk_diode",
        device::Kind::IdealResistor(_) => "ideal_resistor",
        device::Kind::IdealCapacitor(_) => "ideal_capacitor",
        device::Kind::IdealInductor(_) => "ideal_inductor",
        device::Kind::VoltageSource(_) => "voltage_source",
        device::Kind::CurrentSource(_) => "current_source",
        device::Kind::Vcvs(_) => "vcvs",
        device::Kind::Vccs(_) => "vccs",
    })
}

/// `" in X1/X3"` after what a placed cell draws; "" for the cell's own.
fn within(path: &str) -> String {
    if path.is_empty() {
        String::new()
    } else {
        format!(" in {path}")
    }
}

/// Python's `math.sqrt` of an int of up to 129 bits, `high` times 2^128
/// plus `low`, which rounds the int to a float first, ties to even.
fn root(high: bool, low: u128) -> f64 {
    if !high {
        return (low as f64).sqrt();
    }
    // Halved, its lost bit kept as a sticky bit far below a float's 53, so
    // that the conversion rounds as the whole int's would.
    let halved = (low >> 1) | (1u128 << 127) | (low & 1);
    (halved as f64 * 2.0).sqrt()
}

/// `Rect.distance`, as the Python's `_core` gives it: the square root of
/// the exact squared distance, rounded to a float.
fn distance(a: &Rect, b: &Rect) -> f64 {
    if let Some(found) = a.distance(b) {
        return found;
    }
    let gap = |a0: i64, a1: i64, b0: i64, b1: i64| -> u128 {
        let (a0, a1, b0, b1) = (
            i128::from(a0),
            i128::from(a1),
            i128::from(b0),
            i128::from(b1),
        );
        (b0 - a1).max(a0 - b1).max(0) as u128
    };
    let (dx, dy) = (gap(a.x0, a.x1, b.x0, b.x1), gap(a.y0, a.y1, b.y0, b.y1));
    let (low, carried) = (dx * dx).overflowing_add(dy * dy);
    root(carried, low)
}

/// `_nearest_tap`: of `taps`, the nearest to `rect`, the first of those as
/// near; None where there are none.
fn nearest_tap(rect: &Rect, taps: &[usize], shapes: &[Shape]) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for &k in taps {
        let d = distance(rect, &shapes[k].rect);
        let better = match best {
            None => true,
            Some((bd, bk)) => d < bd || (d == bd && k < bk),
        };
        if better {
            best = Some((d, k));
        }
    }
    best.map(|(_, k)| k)
}

/// `_edge`: where a resistor's current enters `head` from `body`, which
/// touches it at an end: the head's first nanometre from their shared edge.
fn edge(body: &Rect, head: &Rect) -> Rect {
    if head.x0 == body.x1 || head.x1 == body.x0 {
        let x = if head.x0 == body.x1 {
            head.x0
        } else {
            head.x1 - 1
        };
        return Rect {
            x0: x,
            y0: head.y0.max(body.y0),
            x1: x + 1,
            y1: head.y1.min(body.y1),
        };
    }
    let y = if head.y0 == body.y1 {
        head.y0
    } else {
        head.y1 - 1
    };
    Rect {
        x0: head.x0.max(body.x0),
        y0: y,
        x1: head.x1.min(body.x1),
        y1: y + 1,
    }
}

/// The words of the OverflowError for an area, or a sum of areas, past
/// the 127 bits that a part holds, where the Python's ints grew: no cell
/// draws one, which is 10^19 µm² and more.
const PAST_127_BITS: &str = "an area past the 127 bits that a part of a current holds";

/// A rectangle's area, as the Python's `Rect.area`.
fn area(rect: &Rect) -> Result<i128, Raised> {
    i128::try_from(rect.wide_area()).map_err(|_| Raised::Overflow(PAST_127_BITS.to_string()))
}

/// The sum of `areas`, as the Python's `sum`.
fn summed(areas: impl IntoIterator<Item = Result<i128, Raised>>) -> Result<i128, Raised> {
    areas.into_iter().try_fold(0i128, |sum, area| {
        sum.checked_add(area?)
            .ok_or_else(|| Raised::Overflow(PAST_127_BITS.to_string()))
    })
}

/// Resistor strips' key: the path of the cell that draws them and their
/// heads' nets, sorted, once each, as the Python's `frozenset`.
type StripsKey = (String, Vec<String>);

/// A resistor strip: its heads, the lower first, and its body, by their
/// indices among the shapes.
type Strip = (usize, usize, usize);

/// Capacitor plates' key: the path of the cell that draws them, the top
/// plate's net and the bottom plate's.
type PlatesKey = (String, String, String);

/// A map in the order of its keys' first insertion, its last value of a
/// key, as a Python dict keeps them.
struct Ordered<K, V> {
    keys: Vec<K>,
    values: HashMap<K, V>,
}

impl<K: Hash + Eq + Clone, V> Ordered<K, V> {
    fn new() -> Self {
        Ordered {
            keys: Vec::new(),
            values: HashMap::new(),
        }
    }

    fn insert(&mut self, key: K, value: V) {
        if self.values.insert(key.clone(), value).is_none() {
            self.keys.push(key);
        }
    }

    fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.keys.iter().map(|k| (k, &self.values[k]))
    }
}

/// entering.py's `inlets_of` of what it read (`read`); with `poly`, a
/// gate's current entering the poly over its finger's channel, and a
/// resistor's on a head of poly at the edge where its body meets it, each a
/// face of its own; and with `held_heads`, a resistor's over the whole of a
/// head that its class's model holds. Refuses as the Python did, at its
/// point (`Refused`): the fingers' error; ElectromigrationError for a finger
/// without poly with a net over its channel, a resistor body without two
/// heads, a capacitor's top plate over no bottom plate or two nets', and
/// strips or plates between two nets that the module's resistors or
/// capacitors on them don't have as many of; a KeyError of a shape of no
/// region; and the first name that isn't text, where the strips are found.
pub fn inlets_of(read: &Read<'_>, poly: bool, held_heads: bool) -> Result<Inlets, Refused> {
    let modules: HashMap<&str, &Module> = (read.package.modules)
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    inlets_of_with_modules(read, &modules, poly, held_heads)
}

type Of<'p, T> = Vec<(String, &'p T)>;

fn make_inlet(device: &str, terminal: &str, region: i64, part: Amount, parts: Amount) -> Inlet {
    Inlet {
        device: device.to_string(),
        terminal: terminal.to_string(),
        region,
        part,
        parts,
    }
}

fn finger_name(f: &Finger) -> String {
    if f.path.is_empty() {
        f.device.clone()
    } else {
        format!("{}/{}", f.path, f.device)
    }
}

/// Indexes tap shapes by net and poly shapes in the spatial `Gates` index.
fn index_taps_and_polys(shapes: &[Shape]) -> (HashMap<&str, Vec<usize>>, Gates) {
    let mut taps: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut polys = Gates::default();
    for (k, shape) in shapes.iter().enumerate() {
        if &*shape.layer == "tap" && !shape.net.is_empty() {
            taps.entry(&shape.net).or_default().push(k);
        }
        if &*shape.layer == "poly" && !shape.net.is_empty() {
            polys.add(k, &shape.rect);
        }
    }
    (taps, polys)
}

/// Each placed cell's module's devices by path and each device's kind by flat
/// name, each in the order first encountered.
struct PlacedModules<'m> {
    placed: Ordered<String, &'m [Device]>,
    kinds: Ordered<String, Option<&'static str>>,
}

fn placed_modules<'m>(
    walk: &[(String, String)],
    modules: &HashMap<&str, &'m Module>,
) -> PlacedModules<'m> {
    let mut placed: Ordered<String, &'m [Device]> = Ordered::new();
    for (path, name) in walk {
        if let Some(m) = modules.get(name.as_str()) {
            let devices: &[Device] = match &m.body {
                Some(module::Body::Netlist(netlist)) => &netlist.devices,
                _ => &[],
            };
            placed.insert(path.clone(), devices);
        }
    }
    let mut kinds: Ordered<String, Option<&'static str>> = Ordered::new();
    for (path, devices) in placed.iter() {
        for d in devices.iter() {
            kinds.insert(cell_tree::flat_name(path, &d.name), kind_of(d));
        }
    }
    PlacedModules { placed, kinds }
}

/// Passive devices grouped by cell path, plus their human-readable descriptions
/// in the order first encountered.
struct PassiveDevices<'m> {
    passives: Ordered<String, String>,
    resistors: HashMap<String, Of<'m, PdkResistor>>,
    capacitors: HashMap<String, Of<'m, PdkCapacitor>>,
    diodes: BTreeMap<String, Of<'m, PdkDiode>>,
}

fn collect_passives<'m>(
    placed: &Ordered<String, &'m [Device]>,
    ends: &HashMap<(String, String), String>,
) -> PassiveDevices<'m> {
    let mut passives: Ordered<String, String> = Ordered::new();
    let mut resistors: HashMap<String, Of<'m, PdkResistor>> = HashMap::new();
    let mut capacitors: HashMap<String, Of<'m, PdkCapacitor>> = HashMap::new();
    let mut diodes: BTreeMap<String, Of<'m, PdkDiode>> = BTreeMap::new();
    for (path, devices) in placed.iter() {
        for d in devices.iter() {
            let name = cell_tree::flat_name(path, &d.name);
            let net = |n: &str| top_net(ends, path, n);
            match &d.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    resistors
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**r));
                    let words = format!("a resistor between {} and {}", net(&r.a), net(&r.b));
                    passives.insert(name, words);
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    capacitors
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**c));
                    let words = format!("a capacitor between {} and {}", net(&c.a), net(&c.b));
                    passives.insert(name, words);
                }
                Some(device::Kind::PdkDiode(diode)) => {
                    diodes
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**diode));
                    let words = format!("a diode from {} to {}", net(&diode.a), net(&diode.c));
                    passives.insert(name, words);
                }
                _ => {}
            }
        }
    }
    PassiveDevices {
        passives,
        resistors,
        capacitors,
        diodes,
    }
}

/// Shared spatial indices and output accumulators while building a cell's
/// `Inlets` in the Python's exact order.
struct Collector<'a> {
    read: &'a Read<'a>,
    poly: bool,
    held_heads: bool,
    region_of: HashMap<usize, usize>,
    taps: HashMap<&'a str, Vec<usize>>,
    polys: Gates,
    inlets: Vec<Inlet>,
    drawn: Vec<String>,
    faces: Vec<Face>,
    entries: Vec<Rect>,
    held: Vec<i64>,
}

impl<'a> Collector<'a> {
    fn new(read: &'a Read<'a>, poly: bool, held_heads: bool) -> Self {
        let region_of = regions(read.shapes);
        let (taps, polys) = index_taps_and_polys(read.shapes);
        Self {
            read,
            poly,
            held_heads,
            region_of,
            taps,
            polys,
            inlets: Vec::new(),
            drawn: Vec::new(),
            faces: Vec::new(),
            entries: Vec::new(),
            held: Vec::new(),
        }
    }

    fn net_of(&self, path: &str, net: &str) -> String {
        top_net(self.read.ends, path, net)
    }

    /// A shape of no region, as the Python's dict lookup refused it.
    fn region(&self, k: usize) -> Result<i64, Raised> {
        self.region_of
            .get(&k)
            .map(|&r| r as i64)
            .ok_or(Raised::Key(k as i64))
    }

    fn add_poly_face(&mut self, plate: usize, rect: Rect) -> i64 {
        let key = (2 * self.read.shapes.len() + self.faces.len()) as i64;
        self.faces.push(Face {
            key,
            plate,
            layer: "poly".to_string(),
            rect,
        });
        key
    }

    fn add_mosfet_inlets(&mut self, placed: &Ordered<String, &[Device]>) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let every = self.read.fingers.ok_or(Refused::Fingers)?;
        let mut counted: HashMap<String, i128> = HashMap::new();
        for finger in every {
            if !finger.dummy {
                *counted.entry(finger_name(finger)).or_default() += 1;
            }
        }
        let mut bulks: HashMap<(&str, &str), &str> = HashMap::new();
        for (path, devices) in placed.iter() {
            for d in devices.iter() {
                if let Some(device::Kind::Mosfet(m)) = &d.kind {
                    bulks.insert((path.as_str(), d.name.as_str()), m.b.as_str());
                }
            }
        }
        for finger in every {
            if finger.dummy {
                continue;
            }
            let parts = Amount::Int(counted.get(&finger_name(finger)).copied().unwrap_or(0));
            let name = cell_tree::flat_name(&finger.path, &finger.device);
            for (terminal, diffusion) in [
                ("s", finger.source_diffusion),
                ("d", finger.drain_diffusion),
            ] {
                self.inlets.push(make_inlet(
                    &name,
                    terminal,
                    self.region(diffusion)?,
                    Amount::Float(1.0),
                    parts,
                ));
                self.entries.push(finger.channel);
            }
            let Some(gate) = self.polys.first_over(&finger.channel, shapes) else {
                return Err(Refused::Raised(Raised::Electromigration(format!(
                    "{}'s finger at {} has no poly with a net over it, its gate",
                    finger_name(finger),
                    finger.channel
                ))));
            };
            let entry = if self.poly {
                self.add_poly_face(gate, finger.channel)
            } else {
                self.region(gate)?
            };
            self.inlets
                .push(make_inlet(&name, "g", entry, Amount::Float(1.0), parts));
            self.entries.push(finger.channel);
            let bulk_name = bulks
                .get(&(finger.path.as_str(), finger.device.as_str()))
                .copied()
                .unwrap_or("");
            let bulk = self.net_of(&finger.path, bulk_name);
            let tap = nearest_tap(
                &finger.channel,
                self.taps.get(bulk.as_str()).map_or(&[][..], Vec::as_slice),
                shapes,
            );
            if let Some(tap) = tap {
                self.inlets.push(make_inlet(
                    &name,
                    "b",
                    self.region(tap)?,
                    Amount::Float(1.0),
                    parts,
                ));
                self.entries.push(finger.channel);
            }
        }
        Ok(())
    }

    fn add_resistor_inlets(
        &mut self,
        resistors: &HashMap<String, Of<'_, PdkResistor>>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let paths = self.read.paths;
        let found_strips = strips(shapes, self.read.rules)?;
        let holds: HashMap<&str, bool> = (self.read.holds.iter())
            .map(|(name, holds)| (name.as_str(), *holds))
            .collect();
        // The strips by the path of the cell that draws them and their heads'
        // nets, sorted by key, each group in the order first found.
        let mut by_nets: BTreeMap<StripsKey, Vec<Strip>> = BTreeMap::new();
        for &(first, second, body) in &found_strips {
            let mut nets: Vec<String> = vec![
                shapes[first].net.to_string(),
                shapes[second].net.to_string(),
            ];
            nets.sort();
            nets.dedup();
            by_nets
                .entry((paths[body].clone(), nets))
                .or_default()
                .push((first, second, body));
        }
        for ((path, nets), group_strips) in &by_nets {
            let in_path = resistors.get(path).map_or(&[][..], Vec::as_slice);
            self.add_resistor_group(path, nets, group_strips, in_path, &holds)?;
        }
        Ok(())
    }

    fn add_resistor_group(
        &mut self,
        path: &str,
        nets: &[String],
        found_strips: &[Strip],
        resistors_in_path: &[(String, &PdkResistor)],
        holds: &HashMap<&str, bool>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let mut names: Vec<(String, &PdkResistor)> = (resistors_in_path.iter())
            .filter(|(_, r)| {
                let mut ends = vec![self.net_of(path, &r.a), self.net_of(path, &r.b)];
                ends.sort();
                ends.dedup();
                ends.as_slice() == nets
            })
            .map(|(n, r)| (n.clone(), *r))
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        self.drawn.extend(names.iter().map(|(n, _)| n.clone()));
        let expected: i128 = names.iter().map(|(_, r)| i128::from(r.multiplier)).sum();
        if found_strips.len() as i128 != expected {
            let listed: Vec<&str> = names.iter().map(|(n, _)| n.as_str()).collect();
            return Err(Refused::Raised(Raised::Electromigration(format!(
                "the cell has {} resistor strips between {}{}, where the module's resistors on \
                 them ({}) have {expected}",
                found_strips.len(),
                nets.join(" and "),
                within(path),
                if listed.is_empty() {
                    "none".to_string()
                } else {
                    listed.join(", ")
                }
            ))));
        }
        let whole_heads = self.held_heads
            && !names.is_empty()
            && names
                .iter()
                .all(|(_, r)| holds.get(r.device_class.as_str()).copied().unwrap_or(false));
        let count = Amount::Int(found_strips.len() as i128);
        for &(first, second, body) in found_strips {
            let heads = [first, second];
            let mut entry: HashMap<usize, i64> = HashMap::new();
            for h in heads {
                let key = if self.poly && &*shapes[h].layer == "poly" {
                    let rect = if whole_heads {
                        shapes[h].rect
                    } else {
                        edge(&shapes[body].rect, &shapes[h].rect)
                    };
                    self.add_poly_face(h, rect)
                } else {
                    self.region(h)?
                };
                entry.insert(h, key);
            }
            if whole_heads {
                self.held.extend(
                    heads
                        .iter()
                        .filter(|&&h| self.poly && &*shapes[h].layer == "poly")
                        .map(|h| entry[h]),
                );
            }
            for (name, device) in &names {
                for (terminal, end) in [("a", &device.a), ("b", &device.b)] {
                    let net = self.net_of(path, end);
                    // Its ends' nets are its strips' heads', by the filter
                    // above: the Python's `next` found one.
                    let Some(&first_head) = heads.iter().find(|&&h| *shapes[h].net == *net) else {
                        continue;
                    };
                    let mut head = first_head;
                    // A resistor whose ends the cell joins: one end a head.
                    if nets.len() == 1 && terminal == "b" {
                        head = heads[1];
                    }
                    self.inlets.push(make_inlet(
                        name,
                        terminal,
                        entry[&head],
                        Amount::Float(1.0),
                        count,
                    ));
                    self.entries
                        .push(edge(&shapes[body].rect, &shapes[head].rect));
                }
                let body_net = self.net_of(path, &device.body);
                let tap = nearest_tap(
                    &shapes[body].rect,
                    self.taps
                        .get(body_net.as_str())
                        .map_or(&[][..], Vec::as_slice),
                    shapes,
                );
                if let Some(tap) = tap {
                    self.inlets.push(make_inlet(
                        name,
                        "body",
                        self.region(tap)?,
                        Amount::Float(1.0),
                        count,
                    ));
                    self.entries.push(shapes[body].rect);
                }
            }
        }
        Ok(())
    }

    fn add_capacitor_inlets(
        &mut self,
        capacitors: &HashMap<String, Of<'_, PdkCapacitor>>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let paths = self.read.paths;
        // Each top plate and its bottom plate, by the path of the cell that
        // draws them and their nets.
        let mut by_plates: BTreeMap<PlatesKey, Vec<(Face, Face)>> = BTreeMap::new();
        for (top, bottom) in plates(shapes, self.read.rules)? {
            let key = (
                paths[top.plate].clone(),
                shapes[top.plate].net.to_string(),
                shapes[bottom.plate].net.to_string(),
            );
            by_plates.entry(key).or_default().push((top, bottom));
        }
        for ((path, a, b), pairs) in &by_plates {
            let path: &str = path;
            let mut named: Vec<(&String, i128)> =
                (capacitors.get(path).map_or(&[][..], Vec::as_slice).iter())
                    .filter(|(_, c)| self.net_of(path, &c.a) == *a && self.net_of(path, &c.b) == *b)
                    .map(|(n, c)| (n, i128::from(c.multiplier)))
                    .collect();
            named.sort_by(|x, y| x.0.cmp(y.0));
            let names: Vec<&String> = named.iter().map(|(n, _)| *n).collect();
            self.drawn.extend(names.iter().map(|n| (*n).clone()));
            let expected: i128 = named.iter().map(|(_, m)| m).sum();
            if pairs.len() as i128 != expected {
                let listed: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
                return Err(Refused::Raised(Raised::Electromigration(format!(
                    "the cell has {} capacitor top plates of {a} over bottom plates of {b}{}, \
                     where the module's capacitors on them ({}) have {expected}",
                    pairs.len(),
                    within(path),
                    if listed.is_empty() {
                        "none".to_string()
                    } else {
                        listed.join(", ")
                    }
                ))));
            }
            let whole = summed(pairs.iter().map(|(top, _)| area(&top.rect)))?;
            for name in &names {
                for (top, bottom) in pairs {
                    let part = Amount::Int(area(&top.rect)?);
                    self.inlets
                        .push(make_inlet(name, "a", top.key, part, Amount::Int(whole)));
                    self.inlets
                        .push(make_inlet(name, "b", bottom.key, part, Amount::Int(whole)));
                    self.entries.extend([top.rect, top.rect]);
                }
            }
        }
        Ok(())
    }

    fn add_diode_inlets(
        &mut self,
        diodes: &BTreeMap<String, Of<'_, PdkDiode>>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        // By path, sorted, as the Python sorted them.
        for (path, placed_diodes) in diodes {
            let drawings = diode_diffusions(
                shapes,
                self.read.paths,
                self.read.rules,
                &self.taps,
                path,
                self.read.junctions,
            );
            for (name, device) in placed_diodes {
                let (junction, inner, outer) = sides(self.read.junctions, device);
                let (inner_end, outer_end) = if inner == "a" {
                    (&device.a, &device.c)
                } else {
                    (&device.c, &device.a)
                };
                let net = self.net_of(path, inner_end);
                let other = self.net_of(path, outer_end);
                let mut size = [i128::from(device.width_nm), i128::from(device.length_nm)];
                size.sort();
                let diffusions: Vec<(usize, usize)> = (drawings.iter())
                    .filter(|(k, _, nets)| {
                        let (w, h) = shapes[*k].rect.spans();
                        let mut drawn_size = [w, h];
                        drawn_size.sort();
                        nets.0 == device.cell
                            && nets.1 == net
                            && nets.2 == other
                            && drawn_size == size
                    })
                    .map(|(k, tap, _)| (*k, *tap))
                    .collect();
                if junction.is_none() || diffusions.is_empty() {
                    continue;
                }
                self.drawn.push(name.clone());
                let whole = summed(diffusions.iter().map(|(k, _)| area(&shapes[*k].rect)))?;
                for (k, tap) in diffusions {
                    let part = area(&shapes[k].rect)?;
                    self.inlets.push(make_inlet(
                        name,
                        inner,
                        self.region(k)?,
                        Amount::Int(part),
                        Amount::Int(whole),
                    ));
                    self.entries.push(shapes[k].rect);
                    self.inlets.push(make_inlet(
                        name,
                        outer,
                        self.region(tap)?,
                        Amount::Int(part),
                        Amount::Int(whole),
                    ));
                    self.entries.push(shapes[k].rect);
                }
            }
        }
        Ok(())
    }

    fn finish(
        mut self,
        kinds: Ordered<String, Option<&'static str>>,
        passives: Ordered<String, String>,
    ) -> Inlets {
        self.drawn.sort();
        self.drawn.dedup();
        self.held.sort_unstable();
        self.held.dedup();
        Inlets {
            inlets: self.inlets,
            kinds: kinds.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            passives: passives
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            drawn: self.drawn,
            faces: self.faces,
            entries: self.entries,
            held: self.held,
        }
    }
}

/// As [`inlets_of`], reading the circuit's modules from `modules`, a map by
/// name holding the last module of each name in `read.package`.
pub fn inlets_of_with_modules(
    read: &Read<'_>,
    modules: &HashMap<&str, &Module>,
    poly: bool,
    held_heads: bool,
) -> Result<Inlets, Refused> {
    let mut collector = Collector::new(read, poly, held_heads);
    let PlacedModules { placed, kinds } = placed_modules(read.walk, modules);
    collector.add_mosfet_inlets(&placed)?;
    let passives = collect_passives(&placed, read.ends);
    // The Python first read the shapes' names as text here.
    if read.unread.is_some() {
        return Err(Refused::Unread);
    }
    collector.add_resistor_inlets(&passives.resistors)?;
    collector.add_capacitor_inlets(&passives.capacitors)?;
    collector.add_diode_inlets(&passives.diodes)?;
    Ok(collector.finish(kinds, passives.passives))
}

/// `_strips`: each resistor strip of `shapes`, the indices of a head at
/// each of its ends, the lower first, and of its body. Raises
/// ElectromigrationError for a body that is no strip.
fn strips(shapes: &[Shape], rules: &LayoutRules) -> Result<Vec<(usize, usize, usize)>, Raised> {
    let view: Vec<passive_shapes::Shape<'_>> = (shapes.iter())
        .map(|s| passive_shapes::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let layers: Vec<(&str, &str)> = (rules.resistors.iter())
        .map(|r| (r.body.as_str(), r.head.as_str()))
        .collect();
    let (found, problems) = passive_shapes::strips(&view, &layers);
    if let Some((k, problem)) = problems.first() {
        return Err(Raised::Electromigration(format!(
            "the resistor body at {}: {problem}",
            shapes[*k].rect
        )));
    }
    Ok((found.iter())
        .map(|strip| {
            let (a, b) = (strip.start[0], strip.end[0]);
            (a.min(b), a.max(b), strip.body)
        })
        .collect())
}

/// shapes.py's `plates`: each MIM capacitor's top plate's face and its
/// bottom plate's. Raises ElectromigrationError for a top plate over no
/// bottom plate, or over bottom plates of two nets.
pub fn plates(shapes: &[Shape], rules: &LayoutRules) -> Result<Vec<(Face, Face)>, Raised> {
    let view: Vec<passive_shapes::Shape<'_>> = (shapes.iter())
        .map(|s| passive_shapes::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let layers: Vec<(&str, &str)> = (rules.capacitors.iter())
        .map(|c| (c.plate.as_str(), c.bottom.as_str()))
        .collect();
    let (found, problems) = passive_shapes::plates(&view, &layers);
    if let Some((k, problem)) = problems.first() {
        let shape = &shapes[*k];
        return Err(Raised::Electromigration(format!(
            "the capacitor's top plate of {} at {} is {problem}",
            shape.net, shape.rect
        )));
    }
    Ok((found.iter())
        .map(|plate| {
            let (top, bottom) = (&shapes[plate.top], &shapes[plate.bottoms[0]]);
            (
                Face {
                    key: plate.top as i64,
                    plate: plate.top,
                    layer: top.layer.to_string(),
                    rect: top.rect,
                },
                Face {
                    key: (shapes.len() + plate.top) as i64,
                    plate: plate.bottoms[0],
                    layer: bottom.layer.to_string(),
                    rect: top.rect,
                },
            )
        })
        .collect())
}

/// `_sides`: a diode's class's junction, None for a cell of no class, and
/// its terminals: its diffusion's, then the substrate's or the well's.
fn sides(
    junctions: &[(String, i32)],
    device: &circuit_rust_proto::ledare::PdkDiode,
) -> (Option<i32>, &'static str, &'static str) {
    let junction = (junctions.iter())
        .find(|(cell, _)| *cell == device.cell)
        .map(|(_, junction)| *junction);
    if junction == Some(Junction::N_IN_SUBSTRATE.to_i32()) {
        (junction, "c", "a")
    } else {
        (junction, "a", "c")
    }
}

/// `_diode_diffusions`: each diode's diffusion that the cell at `path`
/// draws, with the tap nearest it that ties its well or the substrate, and
/// the class's cell, the diffusion's net and the tap's.
fn diode_diffusions(
    shapes: &[Shape],
    paths: &[String],
    rules: &LayoutRules,
    taps: &HashMap<&str, Vec<usize>>,
    path: &str,
    classes: &[(String, i32)],
) -> Vec<(usize, usize, (String, String, String))> {
    // The rules by cell, the last of a cell, sorted by cell.
    let mut by_cell: BTreeMap<&str, &pdk_rust_proto::ledare::DiodeLayout> = BTreeMap::new();
    for d in &rules.diodes {
        by_cell.insert(d.cell.as_str(), d);
    }
    let mut junctions: HashMap<&str, i32> = HashMap::new();
    for (cell, junction) in classes {
        junctions.insert(cell.as_str(), *junction);
    }
    let own: Vec<&Shape> = (shapes.iter().enumerate())
        .filter(|(k, s)| s.net.is_empty() && &*paths[*k] == path)
        .map(|(_, s)| s)
        .collect();
    let wells: Vec<Rect> = (shapes.iter())
        .filter(|s| &*s.layer == "nwell")
        .map(|s| s.rect)
        .collect();
    let mut every: Vec<usize> = taps.values().flatten().copied().collect();
    every.sort_unstable();
    let mut found = Vec::new();
    for (k, shape) in shapes.iter().enumerate() {
        if &*shape.layer != "diff" || shape.net.is_empty() || &*paths[k] != path {
            continue;
        }
        let rect = shape.rect;
        for (cell, layout) in &by_cell {
            let markers: Vec<&str> = layout.markers.iter().map(|m| m.layer.as_str()).collect();
            let marked = own
                .iter()
                .any(|s| markers.contains(&&*s.layer) && s.rect.overlaps(&rect));
            let implanted = own
                .iter()
                .any(|s| *s.layer == *layout.implant && s.rect.contains(&rect));
            if !marked || !implanted {
                continue;
            }
            let around: Vec<Rect> = wells
                .iter()
                .copied()
                .filter(|w| w.contains(&rect))
                .collect();
            let in_well = junctions.get(cell).copied() == Some(Junction::P_IN_NWELL.to_i32());
            if in_well != !around.is_empty() {
                continue;
            }
            let ties: Vec<usize> = if in_well {
                (every.iter().copied())
                    .filter(|&t| around.iter().any(|w| shapes[t].rect.overlaps(w)))
                    .collect()
            } else {
                (every.iter().copied())
                    .filter(|&t| !wells.iter().any(|w| shapes[t].rect.overlaps(w)))
                    .collect()
            };
            if let Some(tap) = nearest_tap(&rect, &ties, shapes) {
                found.push((
                    k,
                    tap,
                    (
                        cell.to_string(),
                        shape.net.to_string(),
                        shapes[tap].net.to_string(),
                    ),
                ));
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "entering_tests.rs"]
mod tests;
