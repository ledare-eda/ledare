// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The units of a cell's PDK resistors and MIM capacitors, each of a device
//! of its module, as passive_units.py found them (proposals/done/layout_in_rust.md,
//! step 15c), which passive_units.py calls through an extension of its own,
//! `ledare.signoff._passive_units`, and which the routing over resistors
//! reads; the matching test reads them through passive_units.py, which
//! keeps its API.
//!
//! A placed cell that records the strips and plates that it draws, each with
//! its device (cell.proto's `Geometry.passives`, `Placed.passives`), gives a
//! unit the device that its record names at the unit's rectangle, an entry
//! of the unit's kind that the unit takes once ([`Record`]). The record names
//! the device alone: the unit's nets, its layers, and its size and its
//! class's markers where the devices on its nets differ in them, are still
//! held to that device; every entry must name a resistor or a capacitor of
//! the cell's module, once a rectangle, and be taken; and every device, a
//! dummy too, must have its own multiplier of units. A record that falls
//! short is an error, never made up for by the nets. The matched cuts hold a
//! cell's strips to the same record, in the same words ([`Record`], [`place`]
//! and [`miscounted`]; signoff/cells/matched.rs's `recorded_heads`).
//!
//! A placed cell that records none, drawn before the record or built by
//! hand, gives a strip's device by its nets: the resistor of the cell's
//! module between its heads' nets; a plate's, the capacitor of the module
//! from the top plate's net to its bottom plate's. A unit is an error if no
//! device of its module is on its nets, or more than one is, but for
//! dummies, devices whose two ends are one net, which are told apart by
//! their size, and pooled where they are of one size. So is a device, or a
//! pool of dummies, of which the cell has other than its multipliers of
//! units.
//!
//! The strips and plates are the crate `passive_shapes`', of each placed
//! cell's shapes as passive_units.py gives them, flat, where they are in the
//! top cell. A strip's heads' cuts are found by where they lie, so that a
//! cell of many strips and cuts costs their counts, not their product
//! (`each_cut_is_held_to_the_heads_near_it`).

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::{
    Device, Module, Package, PdkCapacitor, PdkResistor, device, module,
};
use geometry::{Rect, Region, Within};
use passive_shapes::{
    Direction, capacitor_markers, distinguishing_markers, markers_match, present_markers,
    resistor_body_markers,
};
use pdk_rust_proto::ledare::LayoutRules;

/// A unit's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Resistor,
    Capacitor,
}

impl Kind {
    /// Its unit in words.
    fn unit(self) -> &'static str {
        match self {
            Kind::Resistor => "strip",
            Kind::Capacitor => "plate",
        }
    }

    /// The nets of a device's ends `a` and `b` as its unit reads them: a
    /// strip's either way round, a plate's top first.
    fn nets<'a>(self, a: &'a str, b: &'a str) -> (&'a str, &'a str) {
        match self {
            Kind::Resistor => either_way(a, b),
            Kind::Capacitor => (a, b),
        }
    }

    /// The nets of a unit's or a device's ends `a` and `b` in words.
    pub fn span(self, a: &str, b: &str) -> String {
        match self {
            Kind::Resistor => format!("between {a} and {b}"),
            Kind::Capacitor => format!("from {a} to {b}"),
        }
    }
}

/// A shape as passive_units.py gives it: its layer, its rectangle where it
/// is in the top cell, and its net, "" for none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
}

/// A cell placed in the top cell, at any level, the top's own among them,
/// as passive_units.py gives it of `Cell.walk`, but those drawn elsewhere:
/// its path, its name, whether its placement turns it a quarter, the
/// plates whose turn it records (cell.proto's `Geometry.turned`) and the
/// strips and plates that it records drawing (`Geometry.passives`), each
/// where it is in the top cell with its device, and its shapes, flat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    pub path: String,
    pub name: String,
    pub quarter: bool,
    pub turned: Vec<(Rect, String)>,
    pub passives: Vec<(Rect, String)>,
    pub shapes: Vec<Shape>,
}

/// A placed cell's record of the strips and plates that it draws
/// (`Placed.passives`), as its units are joined to it: each entry by its
/// device's kind and its rectangle, with its device, which the unit
/// recognised there takes, once.
pub struct Record<'a> {
    entries: HashMap<(Kind, Rect), Owner<'a>>,
}

/// A record's entry: its device, and whether a unit has taken it.
struct Owner<'a> {
    device: &'a str,
    taken: bool,
}

impl<'a> Record<'a> {
    /// The record `passives` of a cell whose module's devices are
    /// `devices`, and what is wrong with it, in words to follow the cell's
    /// place, in the record's order: an entry of a device of a placed block,
    /// of none of the module's, or of one that is no PDK resistor or
    /// capacitor, which it leaves out; and a strip or a plate recorded twice,
    /// even of one device, whose first entry it keeps.
    pub fn of(passives: &'a [(Rect, String)], devices: &'a [Device]) -> (Record<'a>, Vec<String>) {
        let kinds: HashMap<&str, Option<Kind>> = devices
            .iter()
            .map(|d| (d.name.as_str(), passive(d).map(|(kind, _)| kind)))
            .collect();
        let mut entries = HashMap::with_capacity(passives.len());
        let mut problems = Vec::new();
        for (rect, device) in passives {
            if device.contains('/') {
                problems.push(format!(
                    ": the cell records a unit at {rect} of {device}, a placed block's device, \
                     not its module's"
                ));
                continue;
            }
            let kind = match kinds.get(device.as_str()) {
                Some(Some(kind)) => *kind,
                Some(None) => {
                    problems.push(format!(
                        ": the cell records a unit at {rect} of {device}, which is no resistor \
                         or capacitor"
                    ));
                    continue;
                }
                None => {
                    problems.push(format!(
                        ": the cell records a unit at {rect} of {device}, which its module hasn't"
                    ));
                    continue;
                }
            };
            match entries.entry((kind, *rect)) {
                Entry::Occupied(first) => {
                    let first: &Owner = first.get();
                    problems.push(format!(
                        ": the cell records the {} at {rect} twice, of {} and of {device}",
                        kind.unit(),
                        first.device
                    ));
                }
                Entry::Vacant(entry) => {
                    entry.insert(Owner {
                        device,
                        taken: false,
                    });
                }
            }
        }
        (Record { entries }, problems)
    }

    /// The device of the unit of `kind` at `rect`, whose entry it takes; or
    /// what is wrong with it, in words to follow its place: no entry of its
    /// kind there, saying what the record has there of the other kind, or
    /// one that another unit at the same place took.
    pub fn take(&mut self, kind: Kind, rect: Rect) -> Result<&'a str, String> {
        if let Some(owner) = self.entries.get_mut(&(kind, rect)) {
            if owner.taken {
                return Err(format!(
                    " is drawn twice over, where the cell records one {} of {}",
                    kind.unit(),
                    owner.device
                ));
            }
            owner.taken = true;
            return Ok(owner.device);
        }
        let other = match kind {
            Kind::Resistor => Kind::Capacitor,
            Kind::Capacitor => Kind::Resistor,
        };
        Err(match self.entries.get(&(other, rect)) {
            Some(owner) => format!(
                " is no {} that the cell records, which records a {} of {} there",
                kind.unit(),
                other.unit(),
                owner.device
            ),
            None => format!(" is no {} that the cell records", kind.unit()),
        })
    }

    /// The entries of `kind` that no unit took, each in words to follow the
    /// cell's place, by their rectangles and then their devices.
    pub fn untaken(&self, kind: Kind) -> Vec<String> {
        let mut left: Vec<(Rect, &str)> = (self.entries.iter())
            .filter(|&(&(of, _), owner)| of == kind && !owner.taken)
            .map(|(&(_, rect), owner)| (rect, owner.device))
            .collect();
        left.sort_unstable();
        let unit = kind.unit();
        (left.into_iter())
            .map(|(rect, device)| {
                format!(
                    ": the cell records a {unit} of {device} at {rect}, where it draws no {unit}"
                )
            })
            .collect()
    }
}

/// A strip of a PDK resistor, or a top plate of a MIM capacitor, where it
/// is in the cell (passive_units.py's `Unit`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub path: String,
    pub module: String,
    pub device: String,
    pub kind: Kind,
    pub body: Rect,
    pub direction: Option<Direction>,
    /// The side of a strip's body that its device's terminal a is on:
    /// "left", "right", "bottom" or "top".
    pub a_side: Option<&'static str>,
    pub contacts: Vec<usize>,
    pub head: String,
    pub well: Within,
    pub region: Option<usize>,
    pub over: Option<Vec<String>>,
    pub dummy: bool,
}

/// Shapes of a cell that aren't units of one device, or devices with other
/// than their multiplier of units in the cell (passive_units.py's
/// `UnitError`): the cell, and each problem in its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitError {
    pub cell: String,
    pub problems: Vec<String>,
}

/// Why a cell's units can't be found: its problems, or the layout rules,
/// whose bytes don't decode and encode back to themselves, which the
/// Python's `passive_shapes` refused where it first read a placed cell's
/// passives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Units(UnitError),
    Rules,
}

impl UnitError {
    /// Its words, as passive_units.py's `UnitError` wrote them.
    pub fn words(&self) -> String {
        format!(
            "{}: its passives aren't the schematic's resistors and capacitors:\n  {}",
            self.cell,
            self.problems.join("\n  ")
        )
    }
}

/// The place of the cell `name` placed at `path` in a problem's words: the
/// top's name, or the path and the name.
pub fn place(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path} ({name})")
    }
}

/// A problem of the cell at `where_`: its place, then `said`.
fn problem(where_: &str, said: String) -> String {
    format!("{where_}{said}")
}

/// A strip's ends, its start's first, by the way its current runs.
fn ends(direction: Direction) -> (&'static str, &'static str) {
    match direction {
        Direction::X => ("left", "right"),
        Direction::Y => ("bottom", "top"),
    }
}

/// A device of a module as its units are matched to it: its ends' nets,
/// its cell, its width and length, and its multiplier.
struct Passive<'a> {
    a: &'a str,
    b: &'a str,
    cell: &'a str,
    size: (i128, i128),
    multiplier: i32,
}

fn resistor(r: &PdkResistor) -> Passive<'_> {
    Passive {
        a: &r.a,
        b: &r.b,
        cell: &r.cell,
        size: (i128::from(r.width_nm), i128::from(r.length_nm)),
        multiplier: r.multiplier,
    }
}

fn capacitor(c: &PdkCapacitor) -> Passive<'_> {
    Passive {
        a: &c.a,
        b: &c.b,
        cell: &c.cell,
        size: (i128::from(c.width_nm), i128::from(c.length_nm)),
        multiplier: c.multiplier,
    }
}

/// `device` as its units are matched to it, with their kind, of a PDK
/// resistor or capacitor; None of any other device, which draws no unit.
fn passive(device: &Device) -> Option<(Kind, Passive<'_>)> {
    match &device.kind {
        Some(device::Kind::PdkResistor(r)) => Some((Kind::Resistor, resistor(r))),
        Some(device::Kind::PdkCapacitor(c)) => Some((Kind::Capacitor, capacitor(c))),
        Some(
            device::Kind::Mosfet(_)
            | device::Kind::PdkDiode(_)
            | device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::VoltageSource(_)
            | device::Kind::CurrentSource(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => None,
    }
}

/// The dummies of `devices` that share their net and their size with
/// another, by name, each with the first of its pool by name, which stands
/// for them all.
fn pools<'a>(devices: &BTreeMap<&'a str, Passive<'a>>) -> HashMap<&'a str, &'a str> {
    let mut pools: BTreeMap<(&str, i128, i128), Vec<&str>> = BTreeMap::new();
    for (name, d) in devices {
        if d.a == d.b {
            pools
                .entry((d.a, d.size.0, d.size.1))
                .or_default()
                .push(name);
        }
    }
    pools
        .into_values()
        .filter(|names| names.len() > 1)
        .flat_map(|names| {
            let first = names[0];
            names.into_iter().map(move |name| (name, first))
        })
        .collect()
}

/// The devices of a kind of a module by the nets of their ends, as a unit
/// finds them, and the first of each nets' by its size, by name, so that a
/// unit reads its own, not every device of the module
/// (`each_unit_reads_its_own_devices`); each one's cell and size; and the
/// sizes and the cells of each nets' devices, which a recorded unit is held
/// to where they are several.
struct Devices<'a> {
    by_nets: HashMap<(&'a str, &'a str), BTreeSet<&'a str>>,
    by_size: HashMap<SizedBy<'a>, &'a str>,
    made: HashMap<&'a str, (&'a str, (i128, i128))>,
    alike: HashMap<(&'a str, &'a str), Alike<'a>>,
    none: BTreeSet<&'a str>,
}

/// What the devices on one pair of nets are made as: their sizes and their
/// cells.
#[derive(Default)]
struct Alike<'a> {
    sizes: BTreeSet<(i128, i128)>,
    cells: BTreeSet<&'a str>,
}

impl<'a> Devices<'a> {
    /// `devices` by `key`, the nets of a device's ends as a unit reads
    /// them.
    fn of(
        devices: &BTreeMap<&'a str, Passive<'a>>,
        key: impl Fn(&Passive<'a>) -> (&'a str, &'a str),
    ) -> Devices<'a> {
        let mut by_nets: HashMap<(&str, &str), BTreeSet<&str>> = HashMap::new();
        let mut by_size: HashMap<SizedBy, &str> = HashMap::new();
        let mut made: HashMap<&str, (&str, (i128, i128))> = HashMap::new();
        let mut alike: HashMap<(&str, &str), Alike> = HashMap::new();
        for (&name, d) in devices {
            by_nets.entry(key(d)).or_default().insert(name);
            by_size.entry((key(d), d.size)).or_insert(name);
            made.insert(name, (d.cell, d.size));
            let made_alike = alike.entry(key(d)).or_default();
            made_alike.sizes.insert(d.size);
            made_alike.cells.insert(d.cell);
        }
        Devices {
            by_nets,
            by_size,
            made,
            alike,
            none: BTreeSet::new(),
        }
    }

    /// The devices whose ends are on `nets`, by name.
    fn on(&self, nets: (&'a str, &'a str)) -> &BTreeSet<&'a str> {
        looked();
        self.by_nets.get(&nets).unwrap_or(&self.none)
    }

    /// The sizes and the cells of the devices whose ends are on `nets`.
    fn alike(&self, nets: (&'a str, &'a str)) -> Option<&Alike<'a>> {
        looked();
        self.alike.get(&nets)
    }

    /// The device of a unit of `size` whose ends are on `nets`: the one;
    /// of dummies, whose ends are one net (`dummies`), the first of its
    /// size by name, or the first of its pool where several are; or what is
    /// wrong with it, to follow the unit's place in an error: of capacitors
    /// that it can't tell apart, all of one cell and size, what to write,
    /// one capacitor, which a layout may draw in several subcells and fill
    /// exclusions (docs/intents.md).
    fn matched(
        &self,
        nets: (&'a str, &'a str),
        pools: &HashMap<&'a str, &'a str>,
        size: (i128, i128),
        between: &str,
        kind: &str,
        dummies: bool,
    ) -> Result<&'a str, String> {
        let candidates = self.on(nets);
        match candidates.len() {
            0 => return Err(format!("{between} is no {kind} of the module")),
            1 => return Ok(candidates.iter().next().copied().expect("one candidate")),
            _ => {}
        }
        let names = || {
            candidates
                .iter()
                .copied()
                .collect::<Vec<&str>>()
                .join(" or ")
        };
        if !dummies {
            let made: BTreeSet<_> = candidates
                .iter()
                .filter_map(|name| self.made.get(name))
                .collect();
            let advice = if kind == "capacitor" && made.len() == 1 {
                let apart = if candidates.len() == 2 {
                    "the two"
                } else {
                    "them"
                };
                format!(
                    "; they are of one cell and size, so write one capacitor with their \
                     multipliers' sum, which a layout may draw in several subcells and fill \
                     exclusions, unless an intent needs {apart} apart"
                )
            } else {
                String::new()
            };
            return Err(format!(
                "{between} is {}, which are on the same nets: the units of parallel {kind}s \
                 can't be told apart{advice}",
                names()
            ));
        }
        let Some(&sized) = self.by_size.get(&(nets, size)) else {
            return Err(format!(
                "{between} is {}, none of them of its size",
                names()
            ));
        };
        Ok(pools.get(sized).copied().unwrap_or(sized))
    }
}

/// A device's ends' nets and its size, by which a dummy is found.
type SizedBy<'a> = ((&'a str, &'a str), (i128, i128));

/// The nets of a resistor's ends as a strip reads them, either way round.
fn either_way<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

/// A PDK class's layout as a recorded unit is held to it: the layers of its
/// strip's body and heads, or of its top and bottom plates, and its markers
/// over a strip's body or a top plate.
struct Layout<'a> {
    layers: (&'a str, &'a str),
    markers: BTreeSet<&'a str>,
}

/// The PDK's layouts of each kind, by their class's cell, the last of a
/// cell's, as the electromigration inlets read them; and every marker layer
/// of them, which a placed cell's unlabelled shapes are read on.
struct Layouts<'a> {
    resistors: HashMap<&'a str, Layout<'a>>,
    capacitors: HashMap<&'a str, Layout<'a>>,
    markers: BTreeSet<&'a str>,
}

impl<'a> Layouts<'a> {
    fn of(rules: &'a LayoutRules) -> Layouts<'a> {
        let resistors: HashMap<&str, Layout> = (rules.resistors.iter())
            .map(|r| {
                let layers = (r.body.as_str(), r.head.as_str());
                let markers = resistor_body_markers(r);
                (r.cell.as_str(), Layout { layers, markers })
            })
            .collect();
        let capacitors: HashMap<&str, Layout> = (rules.capacitors.iter())
            .map(|c| {
                let layers = (c.plate.as_str(), c.bottom.as_str());
                let markers = capacitor_markers(c);
                (c.cell.as_str(), Layout { layers, markers })
            })
            .collect();
        let markers = (resistors.values().chain(capacitors.values()))
            .flat_map(|layout| layout.markers.iter().copied())
            .collect();
        Layouts {
            resistors,
            capacitors,
            markers,
        }
    }
}

/// A placed cell's unlabelled shapes on the PDK's marker layers, by layer,
/// read once, where a unit first needs them.
struct Markers<'s> {
    shapes: &'s [Shape],
    layers: &'s BTreeSet<&'s str>,
    by_layer: Option<HashMap<&'s str, Vec<Rect>>>,
}

impl<'s> Markers<'s> {
    fn of(shapes: &'s [Shape], layers: &'s BTreeSet<&'s str>) -> Markers<'s> {
        Markers {
            shapes,
            layers,
            by_layer: None,
        }
    }

    fn by_layer(&mut self) -> &HashMap<&'s str, Vec<Rect>> {
        let (shapes, layers) = (self.shapes, self.layers);
        self.by_layer.get_or_insert_with(|| {
            let mut by_layer: HashMap<&str, Vec<Rect>> = HashMap::new();
            for s in shapes {
                if s.net.is_empty() && layers.contains(s.layer.as_str()) {
                    by_layer.entry(&s.layer).or_default().push(s.rect);
                }
            }
            by_layer
        })
    }
}

/// A strip or a plate as drawn, which the device that its cell records it
/// of must agree with: its kind; its ends' nets, a strip's start's first, a
/// plate's top's; the layer of its body or top plate, and those of its
/// heads or its bottom plate; its rectangle; and its size in its device's
/// frame, width by length.
struct Drawn<'s> {
    kind: Kind,
    nets: (&'s str, &'s str),
    layer: &'s str,
    ends: BTreeSet<&'s str>,
    rect: Rect,
    size: (i128, i128),
}

/// What is wrong with `drawn`, which its cell records as `owner`'s, a
/// device `device` of the module's `by`, in words to follow its place:
/// other nets than the device's; other layers than its class's layout's,
/// of `layouts`; another size where the devices on its nets are of
/// several; or, where they are of several classes drawn on its layers,
/// other markers over it of those that tell them apart than its class's.
fn held(
    owner: &str,
    device: &Passive<'_>,
    drawn: &Drawn<'_>,
    by: &Devices<'_>,
    layouts: &HashMap<&str, Layout<'_>>,
    markers: &mut Markers<'_>,
) -> Result<(), String> {
    let kind = drawn.kind;
    let nets = kind.nets(device.a, device.b);
    if kind.nets(drawn.nets.0, drawn.nets.1) != nets {
        return Err(format!(
            " ({}) is recorded as {owner}'s, which is {}",
            kind.span(drawn.nets.0, drawn.nets.1),
            kind.span(device.a, device.b)
        ));
    }
    let Some(layout) = layouts.get(device.cell) else {
        return Err(format!(
            " is recorded as {owner}'s, of {}, which the PDK's layout rules don't draw",
            device.cell
        ));
    };
    if drawn.layer != layout.layers.0 || drawn.ends.iter().any(|&l| l != layout.layers.1) {
        return Err(format!(
            " is recorded as {owner}'s, of {}, which the PDK draws on {} and {}",
            device.cell, layout.layers.0, layout.layers.1
        ));
    }
    let Some(alike) = by.alike(nets) else {
        return Ok(());
    };
    if alike.sizes.len() > 1 && drawn.size != device.size {
        let (w, l) = drawn.size;
        let (dw, dl) = device.size;
        return Err(format!(
            " is {w} x {l} nm, recorded as {owner}'s, of {dw} x {dl} nm, beside devices of \
             other sizes on its nets"
        ));
    }
    if alike.cells.len() > 1 {
        let competing: Vec<(&str, BTreeSet<&str>)> = (alike.cells.iter())
            .filter_map(|&cell| {
                (layouts.get(cell))
                    .filter(|other| other.layers == layout.layers)
                    .map(|other| (cell, other.markers.clone()))
            })
            .collect();
        let diff = distinguishing_markers(&competing);
        if !diff.is_empty() {
            let present = present_markers(&diff, markers.by_layer(), &drawn.rect);
            if !markers_match(&layout.markers, &diff, &present) {
                let expected: BTreeSet<&str> =
                    layout.markers.intersection(&diff).copied().collect();
                return Err(format!(
                    " is recorded as {owner}'s, of {}, whose markers of {} would be {}, not {}",
                    device.cell,
                    in_words(&diff),
                    in_words(&expected),
                    in_words(&present)
                ));
            }
        }
    }
    Ok(())
}

/// `layers` in words: joined by "and", or "none".
pub fn in_words(layers: &BTreeSet<&str>) -> String {
    if layers.is_empty() {
        return "none".to_owned();
    }
    layers.iter().copied().collect::<Vec<&str>>().join(" and ")
}

/// The conductors above each capacitor layout's top plate, by its layer,
/// bottom up: its cut's, and those that cuts join above it.
fn above(rules: &LayoutRules) -> HashMap<&str, Vec<String>> {
    let mut stack: Vec<&str> = Vec::new();
    for cut in &rules.cuts {
        if !stack.contains(&cut.above.as_str()) {
            stack.push(&cut.above);
        }
    }
    let mut found = HashMap::new();
    for c in &rules.capacitors {
        let top = rules
            .cuts
            .iter()
            .find(|cut| cut.name == c.plate_cut)
            .map_or("", |cut| cut.above.as_str());
        let over = match stack.iter().position(|layer| *layer == top) {
            Some(at) => stack[at..].iter().map(|s| (*s).to_owned()).collect(),
            None => Vec::new(),
        };
        found.insert(c.plate.as_str(), over);
    }
    found
}

/// The cuts of a cell's shapes that join a resistor's heads, by where
/// they start along x, so that those within a head, which start within
/// it, are found by a search.
struct Cuts {
    /// Each cut's rectangle and its index, by x0.
    by_x: Vec<(Rect, usize)>,
}

impl Cuts {
    fn of(shapes: &[Shape], layers: &BTreeSet<&str>) -> Cuts {
        let mut by_x: Vec<(Rect, usize)> = shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| layers.contains(s.layer.as_str()))
            .map(|(k, s)| (s.rect, k))
            .collect();
        by_x.sort_by_key(|(r, k)| (r.x0, *k));
        Cuts { by_x }
    }

    /// How many cuts lie within any of `heads`: each counted once.
    fn within(&self, heads: &[Rect]) -> usize {
        let mut found = BTreeSet::new();
        for head in heads {
            let from = self.by_x.partition_point(|(r, _)| r.x0 < head.x0);
            for (cut, k) in &self.by_x[from..] {
                count();
                if cut.x0 > head.x1 {
                    break;
                }
                if head.contains(cut) {
                    found.insert(*k);
                }
            }
        }
        found.len()
    }
}

/// Every resistor's strip and capacitor's top plate of the cell `cell`
/// and of the cells placed in it, `placed`, flat, by path and then from the
/// bottom left; `wells` the cell's n-wells, flat, `package` the circuit,
/// whose modules the cells are named after, and `rules` the PDK's layout
/// rules. A [`UnitError`] lists every shape that isn't a unit of exactly
/// one device or pool of dummies, and every device or pool of a cell whose
/// units there are other than its multipliers.
pub fn units(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    package: &Package,
    rules: &LayoutRules,
) -> Result<Vec<Unit>, UnitError> {
    units_of(cell, placed, wells, package, Some(rules)).map_err(|refused| match refused {
        Refused::Units(error) => error,
        Refused::Rules => unreachable!("the rules are read"),
    })
}

/// As [`units`], reading the circuit's modules from `modules`, a map by
/// name holding the last module of each name in the package.
pub fn units_with_modules(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
) -> Result<Vec<Unit>, UnitError> {
    units_of_with_modules(cell, placed, wells, modules, Some(rules)).map_err(
        |refused| match refused {
            Refused::Units(error) => error,
            Refused::Rules => unreachable!("the rules are read"),
        },
    )
}

/// [`units`] of `rules` where they could be read, else None: refused
/// ([`Refused::Rules`]) at the first placed cell whose module the circuit
/// has, as the Python's `passive_shapes` refused them there.
pub fn units_of(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    package: &Package,
    read: Option<&LayoutRules>,
) -> Result<Vec<Unit>, Refused> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    units_of_with_modules(cell, placed, wells, &modules, read)
}

/// As [`units_of`], reading the circuit's modules from `modules`, a map by
/// name holding the last module of each name in the package.
pub fn units_of_with_modules(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    modules: &HashMap<&str, &Module>,
    read: Option<&LayoutRules>,
) -> Result<Vec<Unit>, Refused> {
    let unread = LayoutRules::default();
    let rules = read.unwrap_or(&unread);
    let wells = Region::new(wells.to_vec());
    let heads: BTreeSet<&str> = rules.resistors.iter().map(|r| r.head.as_str()).collect();
    let cut_layers: BTreeSet<&str> = rules
        .cuts
        .iter()
        .filter(|c| c.below.iter().any(|b| heads.contains(b.as_str())))
        .map(|c| c.name.as_str())
        .collect();
    let above = above(rules);
    let resistor_layers: Vec<(&str, &str)> = rules
        .resistors
        .iter()
        .map(|r| (r.body.as_str(), r.head.as_str()))
        .collect();
    let capacitor_layers: Vec<(&str, &str)> = rules
        .capacitors
        .iter()
        .map(|c| (c.plate.as_str(), c.bottom.as_str()))
        .collect();
    let layouts = Layouts::of(rules);
    let mut found: Vec<Unit> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for at in placed {
        let where_ = place(&at.path, &at.name);
        let Some(module) = modules.get(at.name.as_str()).copied() else {
            problems.push(problem(
                &where_,
                format!(": the circuit has no module {}", at.name),
            ));
            continue;
        };
        if read.is_none() {
            return Err(Refused::Rules);
        }
        let devices = match &module.body {
            Some(module::Body::Netlist(netlist)) => netlist.devices.as_slice(),
            _ => &[],
        };
        let mut resistors: BTreeMap<&str, Passive> = BTreeMap::new();
        let mut capacitors: BTreeMap<&str, Passive> = BTreeMap::new();
        // Each kind's devices in the netlist's order, for the counts.
        let mut ordered: Vec<(&str, i32)> = Vec::new();
        let mut ordered_capacitors: Vec<(&str, i32)> = Vec::new();
        for d in devices {
            match passive(d) {
                Some((Kind::Resistor, r)) => {
                    resistors.insert(&d.name, r);
                }
                Some((Kind::Capacitor, c)) => {
                    capacitors.insert(&d.name, c);
                }
                None => {}
            }
        }
        for (name, r) in &resistors {
            ordered.push((name, r.multiplier));
        }
        for (name, c) in &capacitors {
            ordered_capacitors.push((name, c.multiplier));
        }
        // The cell's record of its units, where it keeps one, gives each its
        // device; else their nets do, which pool dummies.
        let mut record = None;
        let mut pools = HashMap::new();
        if at.passives.is_empty() {
            pools = self::pools(&resistors);
            pools.extend(self::pools(&capacitors));
        } else {
            let (read, wrong) = Record::of(&at.passives, devices);
            problems.extend(wrong.into_iter().map(|said| problem(&where_, said)));
            record = Some(read);
        }
        let resistors_by = Devices::of(&resistors, |r| either_way(r.a, r.b));
        let capacitors_by = Devices::of(&capacitors, |c| (c.a, c.b));
        let shapes = &at.shapes;
        let view: Vec<passive_shapes::Shape> = shapes
            .iter()
            .map(|s| passive_shapes::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let cuts = Cuts::of(shapes, &cut_layers);
        let mut markers = Markers::of(shapes, &layouts.markers);
        let mut own: Vec<Unit> = Vec::new();
        let (strips, wrong) = passive_shapes::strips(&view, &resistor_layers);
        for (k, p) in wrong {
            problems.push(problem(
                &where_,
                format!(": resistor body at {}: {p}", shapes[k].rect),
            ));
        }
        for strip in strips {
            let body = shapes[strip.body].rect;
            let (a, b) = (
                shapes[strip.start[0]].net.as_str(),
                shapes[strip.end[0]].net.as_str(),
            );
            // Of 128 bits, as Python's ints held a strip's sides past 64.
            let (width, height) = body.spans();
            let size = match strip.direction {
                Direction::X => (height, width),
                Direction::Y => (width, height),
            };
            let chosen = match &mut record {
                Some(record) => record.take(Kind::Resistor, body).and_then(|owner| {
                    let drawn = Drawn {
                        kind: Kind::Resistor,
                        nets: (a, b),
                        layer: &shapes[strip.body].layer,
                        ends: (strip.start.iter().chain(&strip.end))
                            .map(|&h| shapes[h].layer.as_str())
                            .collect(),
                        rect: body,
                        size,
                    };
                    let device = &resistors[owner];
                    held(
                        owner,
                        device,
                        &drawn,
                        &resistors_by,
                        &layouts.resistors,
                        &mut markers,
                    )
                    .map(|()| owner)
                }),
                None => resistors_by.matched(
                    either_way(a, b),
                    &pools,
                    size,
                    &format!(" ({})", Kind::Resistor.span(a, b)),
                    "resistor",
                    a == b,
                ),
            };
            let name = match chosen {
                Ok(name) => name,
                Err(wrong) => {
                    problems.push(problem(
                        &where_,
                        format!(": resistor body at {body}{wrong}"),
                    ));
                    continue;
                }
            };
            let r = &resistors[name];
            let (first, second) = ends(strip.direction);
            let a_side = (r.a != r.b).then_some(if a == r.a { first } else { second });
            let heads_of =
                |end: &[usize]| -> Vec<Rect> { end.iter().map(|&h| shapes[h].rect).collect() };
            let contacts = vec![
                cuts.within(&heads_of(&strip.start)),
                cuts.within(&heads_of(&strip.end)),
            ];
            let (well, region) = wells.lying(&body);
            own.push(Unit {
                path: at.path.clone(),
                module: at.name.clone(),
                device: name.to_owned(),
                kind: Kind::Resistor,
                body,
                direction: Some(strip.direction),
                a_side,
                contacts,
                head: shapes[strip.start[0]].layer.clone(),
                well,
                region,
                over: None,
                dummy: r.a == r.b,
            });
        }
        // The plates whose turn the cell records, with their devices, each
        // whether a plate is drawn there: by the nets, the last of a
        // rectangle's; by the record, which holds each to its plate, once.
        let mut turned: HashMap<Rect, (&str, bool)> = HashMap::new();
        for (rect, device) in &at.turned {
            if turned.insert(*rect, (device.as_str(), false)).is_some() && record.is_some() {
                problems.push(problem(
                    &where_,
                    format!(": the cell records the turn of the plate at {rect} twice"),
                ));
            }
        }
        // Every pair of plate and bottom layers that the PDK declares reads
        // each shape of its plate layer, and a pair under which a shape is
        // no capacitor's is refused, even where another pair finds it one.
        // `finish` reserves a rectangle only for a pair that matches a pool
        // (layout/draw/finishing_units.rs, `Pools::plates`), so the two agree
        // only where a PDK declares one bottom layer for each plate layer, as
        // both shipped PDKs do (decisions/layout_library.md, "A layout
        // flattens each subcell of its stick diagram as `finish`'s last step,
        // ...").
        let (plates, wrong) = passive_shapes::plates(&view, &capacitor_layers);
        for (k, p) in wrong {
            problems.push(problem(
                &where_,
                format!(
                    ": top plate of {} at {} is {p}",
                    shapes[k].net, shapes[k].rect
                ),
            ));
        }
        for plate in plates {
            let (top, bottom) = (&shapes[plate.top], &shapes[plate.bottoms[0]]);
            let named = match turned.get_mut(&top.rect) {
                Some((named, drawn)) => {
                    *drawn = true;
                    Some(*named)
                }
                None => None,
            };
            let across = named.is_some() != at.quarter;
            let (w, h) = top.rect.spans();
            let sized = if across { (h, w) } else { (w, h) };
            let chosen = match &mut record {
                Some(record) => record.take(Kind::Capacitor, top.rect).and_then(|owner| {
                    if let Some(named) = named.filter(|&named| named != owner) {
                        return Err(format!(
                            " is {named}'s, as the cell records its turn, but {owner}'s, as it \
                             records the plate"
                        ));
                    }
                    let drawn = Drawn {
                        kind: Kind::Capacitor,
                        nets: (&top.net, &bottom.net),
                        layer: &top.layer,
                        ends: (plate.bottoms.iter())
                            .map(|&k| shapes[k].layer.as_str())
                            .collect(),
                        rect: top.rect,
                        size: sized,
                    };
                    let device = &capacitors[owner];
                    held(
                        owner,
                        device,
                        &drawn,
                        &capacitors_by,
                        &layouts.capacitors,
                        &mut markers,
                    )
                    .map(|()| owner)
                }),
                None => capacitors_by
                    .matched(
                        (top.net.as_str(), bottom.net.as_str()),
                        &pools,
                        sized,
                        &format!(" ({})", Kind::Capacitor.span(&top.net, &bottom.net)),
                        "capacitor",
                        top.net == bottom.net,
                    )
                    .and_then(|name| match named {
                        Some(named) if pools.get(named).copied().unwrap_or(named) != name => {
                            Err(format!(
                                " is {named}'s, as the cell records its turn, but is read as \
                                 {name}'s, of another size in its own frame"
                            ))
                        }
                        _ => Ok(name),
                    }),
            };
            let name = match chosen {
                Ok(name) => name,
                Err(wrong) => {
                    problems.push(problem(
                        &where_,
                        format!(": top plate at {}{wrong}", top.rect),
                    ));
                    continue;
                }
            };
            let (well, region) = wells.lying(&top.rect);
            let c = &capacitors[name];
            own.push(Unit {
                path: at.path.clone(),
                module: at.name.clone(),
                device: name.to_owned(),
                kind: Kind::Capacitor,
                body: top.rect,
                direction: None,
                a_side: None,
                contacts: Vec::new(),
                head: String::new(),
                well,
                region,
                over: Some(above.get(top.layer.as_str()).cloned().unwrap_or_default()),
                dummy: c.a == c.b,
            });
        }
        if let Some(record) = &record {
            let mut said: HashSet<Rect> = HashSet::new();
            for (rect, device) in &at.turned {
                if !turned[rect].1 && said.insert(*rect) {
                    problems.push(problem(
                        &where_,
                        format!(
                            ": the cell records the turn of {device}'s plate at {rect}, where it \
                             draws no plate"
                        ),
                    ));
                }
            }
            for kind in [Kind::Resistor, Kind::Capacitor] {
                problems.extend(
                    record
                        .untaken(kind)
                        .into_iter()
                        .map(|said| problem(&where_, said)),
                );
            }
        }
        let mut counts: HashMap<&str, i64> = HashMap::new();
        for unit in &own {
            *counts.entry(unit.device.as_str()).or_default() += 1;
        }
        problems.extend(
            miscounted(&counts, ordered.iter().chain(&ordered_capacitors), &pools)
                .into_iter()
                .map(|said| problem(&where_, said)),
        );
        found.extend(own);
    }
    if !problems.is_empty() {
        return Err(Refused::Units(UnitError {
            cell: cell.to_owned(),
            problems,
        }));
    }
    found.sort_by(|a, b| (&a.path, a.body.y0, a.body.x0).cmp(&(&b.path, b.body.y0, b.body.x0)));
    Ok(found)
}

/// Of `devices`, a cell's by their names and multipliers, each pool of
/// dummies of `pools` as one, those whose units in the cell, `counts` by
/// device, are other than their multipliers, each in words to follow the
/// cell's place, in their names' order.
pub fn miscounted<'a>(
    counts: &HashMap<&str, i64>,
    devices: impl Iterator<Item = &'a (&'a str, i32)>,
    pools: &HashMap<&str, &str>,
) -> Vec<String> {
    let mut expected: BTreeMap<&str, i64> = BTreeMap::new();
    let mut members: HashMap<&str, Vec<&str>> = HashMap::new();
    for &(name, multiplier) in devices {
        let first = pools.get(name).copied().unwrap_or(name);
        *expected.entry(first).or_default() += i64::from(multiplier);
        members.entry(first).or_default().push(name);
    }
    let mut problems = Vec::new();
    for (name, multiplier) in expected {
        let count = counts.get(name).copied().unwrap_or(0);
        if count != multiplier {
            let what = if multiplier == 1 { "unit" } else { "units" };
            let mut who = members[name].clone();
            who.sort_unstable();
            let has = if who.len() > 1 { "have" } else { "has" };
            problems.push(format!(
                ": {} {has} {multiplier} {what} in the schematic but {count} in the cell",
                who.join(" and ")
            ));
        }
    }
    problems
}

#[cfg(test)]
thread_local! {
    /// How many cuts have been held to a head, for
    /// `each_cut_is_held_to_the_heads_near_it`.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many times a unit has looked its devices up, for
    /// `each_unit_reads_its_own_devices` and
    /// `each_recorded_unit_reads_its_own_entry`.
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count() {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + 1));
}

fn looked() {
    #[cfg(test)]
    LOOKED.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "passive_units_tests.rs"]
mod tests;
