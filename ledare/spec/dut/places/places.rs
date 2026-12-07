// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The places of a block's MOSFET fingers and the units of an extracted block's
//! varying devices, ported from `ledare/layout/places.py` (proposal
//! `docs/proposals/block_under_test_in_rust.md`, step 1a).
//!
//! Inputs are validated circuits (`ledare/circuit/validate.rs`), on which this
//! crate is held to `ledare/layout/places.py` float for float, wire byte for
//! wire byte, and word for word. Malformed unvalidated circuits (such as a
//! device without a kind or a passive with a negative multiplier) are refused
//! with an [`Error`] without panicking rather than mirroring Python's
//! incidental exceptions or clamped slices.
//!
//! It refuses a circuit nested deeper than `net_names::LEVELS`, 300 levels,
//! with Python's RecursionError, where places.py walked a few hundred levels
//! further, to Python's recursion limit: deliberately, as the net-name walk
//! that it reuses, which the extraction tool and sign-off's symmetry check
//! read, and the drawing program (ledare/layout/draw/row_cells.rs's `LEVELS`)
//! refuse one, and as walking deeper here alone would mean a second copy of
//! the net-name walk (docs/proposals/block_under_test_in_rust.md, "What it
//! doesn't carry over"). Circuit validation itself takes deeper hierarchies.
//! No block or fixture of this repository's spec checks nests near it, the
//! longest chain of children being three targets; a block under test reaches
//! it only where a test draws and extracts a shallower circuit than the
//! block's schematic with the same flat netlist, and its check then fails
//! with that error.
//!
//! Copies left for step 4 of the proposal, each to become one implementation
//! with the code it came from: the bounding box ([`bbox`], which the records
//! crate reads too), with the golden runner's (`block_golden.rs`'s `cell_box`),
//! in a crate beside `cell_tree`; `device_cell` and `devices_with_paths`,
//! copies of `net_names`' cell lookup and walk, in `net_names` as one walk;
//! and `format_um`, places.py's `_um`, with sign-off's symmetry check's
//! (`allocation.rs`'s `um`). `TypedDeviceCard` and `extracted_cells` compute
//! again what other crates compute, without copying them, and are left for
//! later (the proposal's "Left for later").
//!
//! - [`drawn`]: the places of a drawn cell's MOSFET fingers, from the cell's
//!   centre, without the dummies that the cells report.
//! - [`extracted`]: each extracted MOSFET card given the drawn finger whose
//!   channel holds its point, refusing every mismatch with `PlacesError`'s
//!   exact words.
//! - [`units`]: each varying device's unit index — MOSFET fingers ranked by
//!   place `(y, x)`, and passives dealt from their pools by cell, nets, and
//!   whole-nm size in netlist order to schematic devices sorted by path.
//! - [`attach_places`] and [`attach`]: the cell-top, pre-layout module-top,
//!   and missing-points checks of `places.attach`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use buffa::{EnumValue, MessageField};
pub use cell_tree::{Refusal as CellTreeRefusal, Tree};
use circuit_rust_proto::ledare::{
    Cards, Device, Module, Package, Polarity as ProtoPolarity, cards, device, module,
};
use compile_rust_proto::ledare::sim as compile;
use extraction_rust_proto::ledare::{Extraction, extraction};
use fingers::Found;
pub use geometry::Rect;
use net_names::Raised;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use tree_fingers::FingerError;

mod bbox;
pub use bbox::{BboxError, bbox};

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;

/// A MOSFET's polarity (`ledare/sim/gradient.py`'s `Polarity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Polarity {
    Nmos,
    Pmos,
}

impl Polarity {
    /// As `ledare/sim/gradient.py` and `compile.proto` spell it: `"nmos"` or
    /// `"pmos"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Polarity::Nmos => "nmos",
            Polarity::Pmos => "pmos",
        }
    }
}

/// Where a MOSFET finger is: the centre of its channel, from the centre of its
/// block's cell, in nm (`ledare/sim/gradient.py`'s `Place`).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// The schematic MOSFET, with the path of instances it is in (`"M1"`,
    /// `"X1/M1"`).
    pub device: String,
    pub polarity: Polarity,
    pub x: f64,
    pub y: f64,
    /// In an extracted netlist, the SPICE instance that is the finger (`"X4"`);
    /// `""` in a schematic.
    pub instance: String,
}

impl Place {
    /// Encodes this place as `ledare.sim.Place`, matching `protocol.py`'s
    /// `_annotated` (`Quantity(value=place.x, unit="nm")`).
    pub fn to_proto(&self) -> compile::Place {
        compile::Place {
            device: self.device.clone(),
            polarity: self.polarity.as_str().to_string(),
            x: MessageField::some(Quantity {
                value: Some(self.x),
                unit: Some("nm".to_string()),
                ..Default::default()
            }),
            y: MessageField::some(Quantity {
                value: Some(self.y),
                unit: Some("nm".to_string()),
                ..Default::default()
            }),
            instance: self.instance.clone(),
            ..Default::default()
        }
    }
}

/// Encodes `places` as `ledare.sim.Places`.
pub fn places_proto(places: &[Place]) -> compile::Places {
    compile::Places {
        places: places.iter().map(Place::to_proto).collect(),
        ..Default::default()
    }
}

/// A device of an extracted netlist of a cell that varies: a unit of a
/// schematic device (`ledare/sim/mismatch.py`'s `Unit`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Unit {
    /// Its SPICE instance in the netlist (`"X4"`).
    pub instance: String,
    /// The schematic device, with the path of instances it is in (`"M1"`,
    /// `"X1/M1"`).
    pub device: String,
    pub index: i32,
    /// The schematic device's cell, whose random parameters the unit takes.
    pub cell: String,
}

impl Unit {
    /// Encodes this unit as `ledare.sim.Unit`.
    pub fn to_proto(&self) -> compile::Unit {
        compile::Unit {
            instance: self.instance.clone(),
            device: self.device.clone(),
            index: self.index,
            cell: self.cell.clone(),
            ..Default::default()
        }
    }
}

/// Encodes `units` as `ledare.sim.Units`.
pub fn units_proto(units: &[Unit]) -> compile::Units {
    compile::Units {
        units: units.iter().map(Unit::to_proto).collect(),
        ..Default::default()
    }
}

/// What [`attach`] computes of a block under test: its fingers' places, and
/// for an extracted block (a module of cards) its units too.
#[derive(Clone, Debug, PartialEq)]
pub struct Attached {
    pub places: Vec<Place>,
    pub units: Option<Vec<Unit>>,
}

/// An extracted netlist's devices aren't the drawn cell's fingers, one to one,
/// or its passives don't match the schematic's pools (`places.py`'s
/// `PlacesError`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacesError {
    pub cell: String,
    pub problems: Vec<String>,
}

impl PlacesError {
    pub fn new(cell: impl Into<String>, problems: Vec<String>) -> Self {
        Self {
            cell: cell.into(),
            problems,
        }
    }
}

impl fmt::Display for PlacesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: the extracted devices aren't the drawn fingers, one to one:\n  {}",
            self.cell,
            self.problems.join("\n  ")
        )
    }
}

impl std::error::Error for PlacesError {}

/// Every refusal that [`drawn`], [`extracted`], [`units`], [`attach_places`],
/// and [`attach`] can return, preserving Python's exception kind and exact
/// message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// `PlacesError` from `extracted`, `units`, or `attach` on cards without points.
    Places(PlacesError),
    /// `FingerError` from `tree_fingers::of_tree`.
    Fingers(FingerError),
    /// `OverflowError` from transforming a shape or bounding box past 64 bits.
    Overflow,
    /// `CellError` from `Cell.bbox` on an empty cell or placed child cell.
    EmptyCell(String),
    /// `ValueError` from `attach`: the cell's top isn't `package.top`.
    WrongCell { cell: String, module: String },
    /// `ValueError` from `attach`: a pre-layout block's module isn't `package.top`.
    WrongBlock { block: String, module: String },
    /// A refusal from `net_names` (e.g. `NamesError`, `KeyError`, `AttributeError`).
    Names(Raised),
}

impl Error {
    /// The Python exception class name that `places.py` raises for this error.
    pub fn kind(&self) -> &str {
        match self {
            Error::Places(_) => "PlacesError",
            Error::Fingers(_) => "FingerError",
            Error::Overflow => "OverflowError",
            Error::EmptyCell(_) => "CellError",
            Error::WrongCell { .. } | Error::WrongBlock { .. } => "ValueError",
            Error::Names(raised) => raised.class.as_str(),
        }
    }

    /// The `problems` list for `PlacesError` or `FingerError`, else `None`.
    pub fn problems(&self) -> Option<&[String]> {
        match self {
            Error::Places(e) => Some(&e.problems),
            Error::Fingers(e) => Some(&e.problems),
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Places(e) => e.fmt(f),
            Error::Fingers(e) => e.fmt(f),
            Error::Overflow => cell_tree::Overflow.fmt(f),
            Error::EmptyCell(name) => write!(f, "{name} is empty"),
            Error::WrongCell { cell, module } => {
                write!(f, "the cell is {cell}, not the block's module, {module}")
            }
            Error::WrongBlock { block, module } => {
                write!(f, "{block} isn't the block whose cell this is, {module}")
            }
            Error::Names(raised) => f.write_str(&raised.words),
        }
    }
}

impl std::error::Error for Error {}

impl From<BboxError> for Error {
    fn from(err: BboxError) -> Self {
        match err {
            BboxError::Empty(name) => Error::EmptyCell(name),
            BboxError::Overflow => Error::Overflow,
        }
    }
}

impl From<tree_fingers::Refused> for Error {
    fn from(err: tree_fingers::Refused) -> Self {
        match err {
            tree_fingers::Refused::Overflow => Error::Overflow,
            tree_fingers::Refused::Fingers(f) => Error::Fingers(f),
        }
    }
}

/// The transistor channel points from an extraction's typed result
/// (`extraction.proto`'s `points`), keyed by card name (last entry wins, as in
/// Python's dict comprehension in `extracted.py`).
pub fn points_of(extraction: &Extraction) -> BTreeMap<String, (i64, i64)> {
    extraction
        .points
        .iter()
        .map(|p| (p.device.clone(), (p.x_nm, p.y_nm)))
        .collect()
}

/// The passive device sizes in whole nm from an extraction's typed result
/// (`extraction.proto`'s `Device.size`), keyed by card name (last entry wins,
/// as in `extracted.py`).
pub fn sizes_of(extraction: &Extraction) -> BTreeMap<String, (i64, i64)> {
    extraction
        .cards
        .iter()
        .filter_map(|card| match card.element.as_ref() {
            Some(extraction::card::Element::Device(device)) => device
                .size
                .as_option()
                .map(|s| (card.name.clone(), (s.width_nm, s.length_nm))),
            Some(
                extraction::card::Element::Resistor(_)
                | extraction::card::Element::Capacitor(_)
                | extraction::card::Element::Comment(_),
            )
            | None => None,
        })
        .collect()
}

/// The polarity of each MOSFET of `package`, by `(module_name, device_name)`,
/// matching `places.py`'s `_polarities`.
fn polarities(package: &Package) -> HashMap<(&str, &str), Polarity> {
    let mut map = HashMap::new();
    for module in &package.modules {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        for device in &netlist.devices {
            if let Some(device::Kind::Mosfet(mosfet)) = &device.kind {
                let polarity = if mosfet.polarity == EnumValue::Known(ProtoPolarity::PMOS) {
                    Polarity::Pmos
                } else {
                    Polarity::Nmos
                };
                map.insert((module.name.as_str(), device.name.as_str()), polarity);
            }
        }
    }
    map
}

/// A finger's device name with its instance path (`Finger.name`: `"M1"` or
/// `"X1/M1"`).
fn finger_name(finger: &Found) -> String {
    if finger.path.is_empty() {
        finger.device.clone()
    } else {
        format!("{}/{}", finger.path, finger.device)
    }
}

/// The place of `finger` relative to `cell_box`, mirroring Python's exact
/// integer arithmetic `(x0 + x1 - bx0 - bx1) / 2` followed by true division.
fn make_place(finger: &Found, cell_box: Rect, polarity: Polarity, instance: String) -> Place {
    let dx = i128::from(finger.channel.x0) + i128::from(finger.channel.x1)
        - i128::from(cell_box.x0)
        - i128::from(cell_box.x1);
    let dy = i128::from(finger.channel.y0) + i128::from(finger.channel.y1)
        - i128::from(cell_box.y0)
        - i128::from(cell_box.y1);
    Place {
        device: finger_name(finger),
        polarity,
        x: python_format::true_divide_wide(dx, 2),
        y: python_format::true_divide_wide(dy, 2),
        instance,
    }
}

/// Lazily computes and caches `bbox(tree)` only when a non-dummy finger needs
/// it, matching `places.py`'s call to `cell.bbox` inside `_place`.
fn cached_bbox(tree: &Tree, slot: &mut Option<Rect>) -> Result<Rect, Error> {
    if let Some(box_) = *slot {
        return Ok(box_);
    }
    let box_ = bbox(tree)?;
    *slot = Some(box_);
    Ok(box_)
}

/// The places of the fingers of finished cell `tree` and of the cells placed
/// in it, whose modules are `package`'s, from the cell's centre, without the
/// dummies that the cells report (`places.py`'s `drawn`).
pub fn drawn(tree: &Tree, package: &Package) -> Result<Vec<Place>, Error> {
    let polarity = polarities(package);
    let found = tree_fingers::of_tree(tree, package)?;
    let mut cell_box: Option<Rect> = None;
    let mut places = Vec::new();
    for finger in &found {
        if finger.dummy {
            continue;
        }
        let box_ = cached_bbox(tree, &mut cell_box)?;
        let pol = *polarity
            .get(&(finger.module.as_str(), finger.device.as_str()))
            .ok_or_else(|| {
                Error::Names(Raised::new(
                    "KeyError",
                    format!(
                        "({}, {})",
                        ledare_literals::quoted(&finger.module),
                        ledare_literals::quoted(&finger.device)
                    ),
                ))
            })?;
        places.push(make_place(finger, box_, pol, String::new()));
    }
    Ok(places)
}

/// Adapter implementing [`net_names::Card`] directly over `circuit.proto`'s
/// typed `Cards.Card` device elements, matching `names.py`'s
/// `extracted_devices` without flattening through SPICE text.
struct TypedDeviceCard<'a> {
    name: &'a str,
    device: &'a cards::Device,
}

impl net_names::Card for TypedDeviceCard<'_> {
    fn words(&self) -> &[String] {
        &[]
    }

    fn name(&self) -> Result<&str, Raised> {
        Ok(self.name)
    }

    fn kind(&self) -> Result<char, Raised> {
        // Python's `card.name[:1] in _EXTRACTED_PREFIXES` (names.py:215) treats
        // `""` as a substring of `_EXTRACTED_PREFIXES`, so a device card with
        // an empty name is accepted as an extracted device. `net_names` only
        // checks prefix membership via `kind()`, where `'X'` is always present.
        Ok(self.name.chars().next().unwrap_or('X'))
    }

    fn nodes(&self) -> Vec<&str> {
        self.device.nets.iter().map(String::as_str).collect()
    }

    fn value(&self) -> Result<&str, Raised> {
        Ok(self.device.cell.as_str())
    }
}

/// The device cards of `cards` (skipping parasitic resistors, capacitors, and
/// unset elements, matching `names.py`'s `card.WhichOneof("element") == "device"`).
fn device_cards(cards: &Cards) -> Vec<TypedDeviceCard<'_>> {
    cards
        .cards
        .iter()
        .filter_map(|card| match &card.element {
            Some(cards::card::Element::Device(device)) => Some(TypedDeviceCard {
                name: &card.name,
                device,
            }),
            Some(cards::card::Element::Resistor(_) | cards::card::Element::Capacitor(_)) | None => {
                None
            }
        })
        .collect()
}

/// The dummies that `tree` and the cells placed in it report, by module name,
/// built via `tree_fingers::dummies` (matching `dummies.py`'s `by_module`).
fn dummies_by_module(tree: &Tree) -> HashMap<String, Vec<Device>> {
    let mut found = HashMap::new();
    for at in 0..tree.cells().len() {
        let cell_dummies = tree_fingers::dummies(tree, at);
        if !cell_dummies.is_empty() {
            let devices: Vec<Device> = cell_dummies
                .into_iter()
                .map(|(name, mosfet)| Device {
                    name,
                    kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                    ..Default::default()
                })
                .collect();
            found.insert(tree.name(at).to_string(), devices);
        }
    }
    found
}

/// Formats `nm` in micrometres as Python's `f"{nm / 1000:g}"`.
fn um_g(nm: i64) -> String {
    python_format::format_g(python_format::true_divide(nm, 1000))
}

/// The places of the transistors of the extracted netlist's `cards`, each a
/// finger of the drawn cell `tree` (of `package`'s top module), given each
/// device's channel point in `points` (`places.py`'s `extracted`).
pub fn extracted(
    cards: &Cards,
    tree: &Tree,
    package: &Package,
    points: &BTreeMap<String, (i64, i64)>,
) -> Result<Vec<Place>, Error> {
    let mosfets = net_names::mosfet_cells(package);
    let empty_diodes: HashSet<String> = HashSet::new();

    let mut schematic: HashMap<String, net_names::Device> = net_names::schematic_devices(package)
        .map_err(Error::Names)?
        .into_iter()
        .map(|d| (d.name.clone(), d))
        .collect();
    let dummies = dummies_by_module(tree);
    for d in net_names::dummy_devices(package, &dummies).map_err(Error::Names)? {
        schematic.insert(d.name.clone(), d);
    }

    let flat_nets = net_names::flat_nets(package).map_err(Error::Names)?;
    let typed_cards = device_cards(cards);
    // BTreeMap sorts by device name (matching `sorted(devices.items())`) and
    // keeps the last entry on duplicate names (matching Python's dict comp).
    let mut devices: BTreeMap<String, net_names::Device> = BTreeMap::new();
    for d in net_names::extracted_devices(&typed_cards, &flat_nets).map_err(Error::Names)? {
        if mosfets.contains(&d.cell) {
            devices.insert(d.name.clone(), d);
        }
    }

    let polarity = polarities(package);
    let found = tree_fingers::of_tree(tree, package)?;
    let mut cell_box: Option<Rect> = None;
    let mut problems: Vec<String> = Vec::new();
    let mut places: Vec<Place> = Vec::new();
    let mut taken: HashMap<usize, String> = HashMap::new();

    for (name, device) in &devices {
        let Some(&(x, y)) = points.get(name) else {
            problems.push(format!(
                "{name} ({}): the netlist has no point of it",
                device.describe()
            ));
            continue;
        };
        let holding: Vec<(usize, &Found)> = found
            .iter()
            .enumerate()
            .filter(|(_, finger)| {
                finger.channel.x0 <= x
                    && x < finger.channel.x1
                    && finger.channel.y0 <= y
                    && y < finger.channel.y1
            })
            .collect();
        let &[(index, finger)] = holding.as_slice() else {
            let where_ = if holding.is_empty() {
                "no channel".to_string()
            } else {
                format!("{} channels", holding.len())
            };
            problems.push(format!(
                "{name} ({}) at ({}, {}) um is in {where_}",
                device.describe(),
                um_g(x),
                um_g(y),
            ));
            continue;
        };
        let f_name = finger_name(finger);
        if let Some(previous) = taken.get(&index) {
            problems.push(format!(
                "{name} and {previous} are both in {f_name}'s channel at {}",
                finger.channel
            ));
            continue;
        }
        taken.insert(index, name.clone());
        let flat = cell_tree::flat_name(&finger.path, &finger.device);
        let expected = schematic
            .get(&flat)
            .ok_or_else(|| Error::Names(Raised::new("KeyError", ledare_literals::quoted(&flat))))?;
        if device.key(&mosfets, &empty_diodes) != expected.key(&mosfets, &empty_diodes) {
            problems.push(format!(
                "{name} ({}) is in the channel of {f_name} ({}) at {}",
                device.describe(),
                expected.describe(),
                finger.channel,
            ));
            continue;
        }
        if finger.dummy {
            continue;
        }
        let box_ = cached_bbox(tree, &mut cell_box)?;
        let pol = *polarity
            .get(&(finger.module.as_str(), finger.device.as_str()))
            .ok_or_else(|| {
                Error::Names(Raised::new(
                    "KeyError",
                    format!(
                        "({}, {})",
                        ledare_literals::quoted(&finger.module),
                        ledare_literals::quoted(&finger.device)
                    ),
                ))
            })?;
        places.push(make_place(finger, box_, pol, name.clone()));
    }

    for (index, finger) in found.iter().enumerate() {
        if !taken.contains_key(&index) {
            problems.push(format!(
                "{}'s channel at {} holds no device",
                finger_name(finger),
                finger.channel,
            ));
        }
    }

    if !problems.is_empty() {
        return Err(Error::Places(PlacesError::new(tree.name(0), problems)));
    }
    Ok(places)
}

/// The devices of `package`'s top module and of the modules it instantiates,
/// each with its slash-separated instance path (`"X1/R1"`), matching
/// `places.py`'s `_devices` in depth-first order.
fn devices_with_paths(package: &Package) -> Result<Vec<(String, &Device)>, Raised> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let module = |name: &str| {
        modules
            .get(name)
            .copied()
            .ok_or_else(|| Raised::new("KeyError", ledare_literals::quoted(name)))
    };
    let top = module(&package.top)?;
    struct Frame<'a> {
        module: &'a Module,
        path: String,
        next: usize,
    }
    let mut found: Vec<(String, &Device)> = Vec::new();
    let mut active: HashSet<*const Module> = HashSet::new();
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut entering = Some(Frame {
        module: top,
        path: String::new(),
        next: 0,
    });
    loop {
        if let Some(frame) = entering.take() {
            if stack.len() >= net_names::LEVELS || !active.insert(std::ptr::from_ref(frame.module))
            {
                return Err(Raised::new(
                    "RecursionError",
                    "maximum recursion depth exceeded",
                ));
            }
            if let Some(module::Body::Netlist(netlist)) = &frame.module.body {
                for device in &netlist.devices {
                    found.push((format!("{}{}", frame.path, device.name), device));
                }
            }
            stack.push(frame);
        }
        let Some(frame) = stack.last_mut() else {
            return Ok(found);
        };
        let instances = match &frame.module.body {
            Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
            _ => &[],
        };
        let Some(instance) = instances.get(frame.next) else {
            if let Some(done) = stack.pop() {
                active.remove(&std::ptr::from_ref(done.module));
            }
            continue;
        };
        frame.next += 1;
        let inner = module(&instance.module)?;
        let child_path = format!("{}{}/", frame.path, instance.name);
        entering = Some(Frame {
            module: inner,
            path: child_path,
            next: 0,
        });
    }
}

/// The PDK cell name of `device`, matching every variant of `device::Kind`
/// exhaustively (decisions/schematics.md).
fn device_cell(device: &Device) -> Result<&str, Raised> {
    match &device.kind {
        None => Err(Raised::new(
            "ValueError",
            format!(
                "device {} has no kind",
                ledare_literals::quoted(&device.name)
            ),
        )),
        Some(device::Kind::Mosfet(m)) => Ok(&m.cell),
        Some(device::Kind::PdkResistor(r)) => Ok(&r.cell),
        Some(device::Kind::PdkCapacitor(c)) => Ok(&c.cell),
        Some(device::Kind::PdkDiode(d)) => Ok(&d.cell),
        Some(
            device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::VoltageSource(_)
            | device::Kind::CurrentSource(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        ) => Err(Raised::new("AttributeError", "cell")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum PassiveKind {
    Capacitor,
    Resistor,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PoolKey {
    kind: PassiveKind,
    cell: String,
    nets: Vec<String>,
    width_nm: i64,
    length_nm: i64,
}

impl PoolKey {
    fn describe(&self) -> String {
        format!(
            "{} on {}, {}",
            self.cell,
            self.nets.join(" "),
            format_size(self.width_nm, self.length_nm),
        )
    }
}

#[derive(Clone, Debug)]
struct SchematicPassive {
    path: String,
    flat_name: String,
    key: PoolKey,
    multiplier: i32,
}

/// Whole nanometres written in micrometres without losing precision
/// (`places.py`'s `_um`).
fn format_um(nm: i64) -> String {
    let abs = nm.unsigned_abs();
    let whole = abs / 1000;
    let frac = abs % 1000;
    let sign = if nm < 0 { "-" } else { "" };
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let frac_str = format!("{frac:03}");
        format!("{sign}{whole}.{}", frac_str.trim_end_matches('0'))
    }
}

/// `places.py`'s `_size`.
fn format_size(width_nm: i64, length_nm: i64) -> String {
    format!("{} by {} um", format_um(width_nm), format_um(length_nm))
}

/// The PDK's resistor and capacitor classes' kinds, by schematic cell name
/// (`places.py`'s `_passive_kinds`).
fn passive_kinds(pdk: &Pdk) -> HashMap<&str, PassiveKind> {
    let mut kinds = HashMap::new();
    for resistor in &pdk.resistor_classes {
        kinds.insert(resistor.cell.as_str(), PassiveKind::Resistor);
    }
    for capacitor in &pdk.capacitor_classes {
        kinds.insert(capacitor.cell.as_str(), PassiveKind::Capacitor);
    }
    kinds
}

/// Orders `f64` as Python compares floats: `-0.0 == 0.0` (so stable sort keeps
/// input order on a `-0.0`/`+0.0` tie), finite numbers by value, with
/// `total_cmp` fallback for NaN.
fn cmp_f64_python(a: f64, b: f64) -> Ordering {
    if a == b {
        Ordering::Equal
    } else {
        a.total_cmp(&b)
    }
}

/// Insertion-ordered map of `PoolKey -> Vec<SchematicPassive>`, preserving
/// Python's `defaultdict` iteration order so multi-pool error lists match
/// `places.py` line for line.
struct Pools {
    entries: Vec<(PoolKey, Vec<SchematicPassive>)>,
    index: HashMap<PoolKey, usize>,
}

impl Pools {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn push(&mut self, key: PoolKey, passive: SchematicPassive) {
        if let Some(entry) = self
            .index
            .get(&key)
            .and_then(|&at| self.entries.get_mut(at))
        {
            entry.1.push(passive);
        } else {
            let at = self.entries.len();
            self.index.insert(key.clone(), at);
            self.entries.push((key, vec![passive]));
        }
    }
}

/// Which unit of which schematic device of `package` each extracted device of
/// `cards` of a varying cell is (`places.py`'s `units`).
///
/// `facts` is the PDK simulator's `SimulatorFacts` (providing
/// `mismatch_cells`); `estimated` lists the cell names of any mismatch
/// estimates that the check loaded; `sizes` maps each passive card's name to
/// its `(width_nm, length_nm)` from `extraction.proto`'s `Device.size` (or
/// `None` when no typed sizes were supplied).
pub fn units(
    cards: &Cards,
    package: &Package,
    pdk: &Pdk,
    facts: &SimulatorFacts,
    places: &[Place],
    estimated: &[String],
    sizes: Option<&BTreeMap<String, (i64, i64)>>,
) -> Result<Vec<Unit>, Error> {
    let mut varying: HashSet<&str> = facts.mismatch_cells.iter().map(String::as_str).collect();
    varying.extend(estimated.iter().map(String::as_str));

    let walked = devices_with_paths(package).map_err(Error::Names)?;

    let mut cells: HashMap<&str, &str> = HashMap::new();
    for (path, proto) in &walked {
        cells.insert(path.as_str(), device_cell(proto).map_err(Error::Names)?);
    }

    let mut found: Vec<Unit> = Vec::new();
    let mut by_device: BTreeMap<&str, Vec<&Place>> = BTreeMap::new();
    for place in places {
        by_device
            .entry(place.device.as_str())
            .or_default()
            .push(place);
    }
    for (device, mut its) in by_device {
        let cell = *cells.get(device).ok_or_else(|| {
            Error::Names(Raised::new("KeyError", ledare_literals::quoted(device)))
        })?;
        if !varying.contains(cell) {
            continue;
        }
        its.sort_by(|a, b| cmp_f64_python(a.y, b.y).then_with(|| cmp_f64_python(a.x, b.x)));
        for (i, place) in its.into_iter().enumerate() {
            found.push(Unit {
                instance: place.instance.clone(),
                device: device.to_string(),
                index: i32::try_from(i).map_err(|_| Error::Overflow)?,
                cell: cell.to_string(),
            });
        }
    }

    let mut extracted_cells: HashMap<String, String> = HashMap::new();
    for cap in &pdk.capacitor_classes {
        if !cap.extracted_cell.is_empty() {
            extracted_cells.insert(cap.extracted_cell.clone(), cap.cell.clone());
        }
    }
    let mosfets = net_names::mosfet_cells(package);
    let kinds = passive_kinds(pdk);
    let empty_sizes: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let typed_sizes = sizes.unwrap_or(&empty_sizes);

    let mut pools = Pools::new();
    let mut schematic_passives: HashMap<String, SchematicPassive> = HashMap::new();
    let mut passive_order: Vec<SchematicPassive> = Vec::new();

    let flat_devices = net_names::schematic_devices(package).map_err(Error::Names)?;
    for ((path, proto), flat) in walked.iter().zip(flat_devices) {
        let passive = match &proto.kind {
            Some(device::Kind::PdkCapacitor(cap)) => {
                if !varying.contains(cap.cell.as_str()) {
                    continue;
                }
                let key = PoolKey {
                    kind: PassiveKind::Capacitor,
                    cell: cap.cell.clone(),
                    nets: flat.nets,
                    width_nm: cap.width_nm,
                    length_nm: cap.length_nm,
                };
                SchematicPassive {
                    path: path.clone(),
                    flat_name: flat.name,
                    key,
                    multiplier: cap.multiplier,
                }
            }
            Some(device::Kind::PdkResistor(res)) => {
                if !varying.contains(res.cell.as_str()) {
                    continue;
                }
                let [a, b, body]: [String; 3] =
                    flat.nets.try_into().map_err(|nets: Vec<String>| {
                        let msg = if nets.len() < 3 {
                            format!(
                                "not enough values to unpack (expected 3, got {})",
                                nets.len()
                            )
                        } else {
                            "too many values to unpack (expected 3)".to_string()
                        };
                        Error::Names(Raised::new("ValueError", msg))
                    })?;
                let (e0, e1) = if a <= b { (a, b) } else { (b, a) };
                let key = PoolKey {
                    kind: PassiveKind::Resistor,
                    cell: res.cell.clone(),
                    nets: vec![e0, e1, body],
                    width_nm: res.width_nm,
                    length_nm: res.length_nm,
                };
                SchematicPassive {
                    path: path.clone(),
                    flat_name: flat.name,
                    key,
                    multiplier: res.multiplier,
                }
            }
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
            | None => continue,
        };
        pools.push(passive.key.clone(), passive.clone());
        schematic_passives.insert(passive.flat_name.clone(), passive.clone());
        passive_order.push(passive);
    }

    let mut pool_cards: HashMap<PoolKey, Vec<String>> = HashMap::new();
    let mut problems: Vec<String> = Vec::new();
    let typed_cards = device_cards(cards);
    for (device, candidates) in
        net_names::matched(&typed_cards, package, &extracted_cells).map_err(Error::Names)?
    {
        if mosfets.contains(&device.cell) || !varying.contains(device.cell.as_str()) {
            continue;
        }
        let Some(&kind) = kinds.get(device.cell.as_str()) else {
            problems.push(format!(
                "{} ({}): {} isn't a resistor or capacitor class of {}",
                device.name,
                device.describe(),
                device.cell,
                pdk.name,
            ));
            continue;
        };
        let expected_terminals = match kind {
            PassiveKind::Capacitor => 2,
            PassiveKind::Resistor => 3,
        };
        if device.nets.len() != expected_terminals {
            problems.push(format!(
                "{} ({}) has {} terminals, expected {expected_terminals}",
                device.name,
                device.describe(),
                device.nets.len(),
            ));
            continue;
        }
        let Some(&(width_nm, length_nm)) = typed_sizes.get(&device.name) else {
            problems.push(format!(
                "{} ({}) has no size in the extraction's typed result",
                device.name,
                device.describe(),
            ));
            continue;
        };
        if width_nm.min(length_nm) <= 0 {
            problems.push(format!(
                "{} ({}) has a size of {width_nm} by {length_nm} nm in the extraction's typed \
                 result, where a size is above 0",
                device.name,
                device.describe(),
            ));
            continue;
        }
        let cand_passives: Vec<&SchematicPassive> = candidates
            .iter()
            .filter_map(|c| schematic_passives.get(&c.name))
            .collect();
        let ordered_cands: Vec<&SchematicPassive> = if kind == PassiveKind::Capacitor {
            let matching: Vec<&SchematicPassive> = cand_passives
                .iter()
                .copied()
                .filter(|c| c.key.nets == device.nets)
                .collect();
            if matching.is_empty() {
                let mut paths: Vec<&str> = cand_passives.iter().map(|c| c.path.as_str()).collect();
                paths.sort_unstable();
                problems.push(format!(
                    "{} ({}) has plates in the opposite order from {}",
                    device.name,
                    device.describe(),
                    paths.join(", "),
                ));
                continue;
            }
            matching
        } else {
            cand_passives
        };
        let sized: Vec<&SchematicPassive> = ordered_cands
            .iter()
            .copied()
            .filter(|c| (c.key.width_nm, c.key.length_nm) == (width_nm, length_nm))
            .collect();
        let Some(first) = sized.first() else {
            let unique_sizes: BTreeSet<(i64, i64)> = ordered_cands
                .iter()
                .map(|c| (c.key.width_nm, c.key.length_nm))
                .collect();
            let expected_sizes: Vec<String> = unique_sizes
                .into_iter()
                .map(|(w, l)| format_size(w, l))
                .collect();
            problems.push(format!(
                "{} ({}, {}) matches no candidate's size (schematic has {})",
                device.name,
                device.describe(),
                format_size(width_nm, length_nm),
                expected_sizes.join(", "),
            ));
            continue;
        };
        pool_cards
            .entry(first.key.clone())
            .or_default()
            .push(device.name);
    }

    let mut dealt: HashMap<&str, &[String]> = HashMap::new();
    for (key, members) in &pools.entries {
        let mut ordered_members: Vec<&SchematicPassive> = members.iter().collect();
        ordered_members.sort_by(|a, b| a.path.cmp(&b.path));
        let expected: i64 = ordered_members
            .iter()
            .try_fold(0i64, |acc, m| acc.checked_add(i64::from(m.multiplier)))
            .ok_or(Error::Overflow)?;
        let instances = pool_cards.get(key).map_or(&[][..], Vec::as_slice);
        let actual = i64::try_from(instances.len()).map_err(|_| Error::Overflow)?;
        if actual != expected {
            let who: Vec<&str> = ordered_members.iter().map(|m| m.path.as_str()).collect();
            let verb = if ordered_members.len() > 1 {
                "have"
            } else {
                "has"
            };
            let unit_word = if expected == 1 { "unit" } else { "units" };
            problems.push(format!(
                "{} {verb} {expected} {unit_word} in the schematic, but {} in the extracted \
                 netlist ({})",
                who.join(", "),
                instances.len(),
                key.describe(),
            ));
            continue;
        }
        let mut cursor = 0usize;
        for member in ordered_members {
            let Some((end, slice)) = usize::try_from(member.multiplier)
                .ok()
                .and_then(|count| cursor.checked_add(count))
                .and_then(|end| instances.get(cursor..end).map(|slice| (end, slice)))
            else {
                return Err(Error::Names(Raised::new(
                    "ValueError",
                    format!(
                        "{} has multiplier {}, outside the pool's {} cards",
                        member.path,
                        member.multiplier,
                        instances.len(),
                    ),
                )));
            };
            dealt.insert(member.path.as_str(), slice);
            cursor = end;
        }
    }

    for member in &passive_order {
        if let Some(instances) = dealt.get(member.path.as_str()) {
            for (i, name) in instances.iter().enumerate() {
                found.push(Unit {
                    instance: name.clone(),
                    device: member.path.clone(),
                    index: i32::try_from(i).map_err(|_| Error::Overflow)?,
                    cell: member.key.cell.clone(),
                });
            }
        }
    }

    if !problems.is_empty() {
        return Err(Error::Places(PlacesError::new(&package.top, problems)));
    }
    Ok(found)
}

/// Checks `tree`'s top cell against `package.top`, as `places.py`'s `attach`
/// (`draw`) does.
fn check_cell_top(tree: &Tree, package: &Package) -> Result<(), Error> {
    if tree.name(0) != package.top {
        return Err(Error::WrongCell {
            cell: tree.name(0).to_string(),
            module: package.top.clone(),
        });
    }
    Ok(())
}

/// Computes the places of `dut` (a block under test's top module, either
/// `Body::Netlist` before layout or `Body::Cards` after layout) with the
/// checks of `places.py`'s `attach`:
/// - For a module of cards without `points`: `PlacesError` naming `dut.name`.
/// - For a module before layout whose name isn't `package.top`: `WrongBlock`.
/// - For a cell whose top isn't `package.top`: `WrongCell`.
pub fn attach_places(
    dut: &Module,
    tree: &Tree,
    package: &Package,
    points: Option<&BTreeMap<String, (i64, i64)>>,
) -> Result<Vec<Place>, Error> {
    if let Some(module::Body::Cards(cards)) = &dut.body {
        let Some(points) = points else {
            return Err(Error::Places(PlacesError::new(
                &dut.name,
                vec![
                    "its cards come without their devices' points, which the extraction's typed \
                     result gives"
                        .to_string(),
                ],
            )));
        };
        check_cell_top(tree, package)?;
        return extracted(cards, tree, package, points);
    }
    if dut.name != package.top {
        return Err(Error::WrongBlock {
            block: dut.name.clone(),
            module: package.top.clone(),
        });
    }
    check_cell_top(tree, package)?;
    drawn(tree, package)
}

/// Computes both the places and (for an extracted module of cards) the units
/// of `dut`, applying all checks of `places.py`'s `attach`.
#[allow(clippy::too_many_arguments)]
pub fn attach(
    dut: &Module,
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    facts: &SimulatorFacts,
    estimated: &[String],
    points: Option<&BTreeMap<String, (i64, i64)>>,
    sizes: Option<&BTreeMap<String, (i64, i64)>>,
) -> Result<Attached, Error> {
    let found_places = attach_places(dut, tree, package, points)?;
    let found_units = match &dut.body {
        Some(module::Body::Cards(cards)) => Some(units(
            cards,
            package,
            pdk,
            facts,
            &found_places,
            estimated,
            sizes,
        )?),
        Some(module::Body::Netlist(_)) | None => None,
    };
    Ok(Attached {
        places: found_places,
        units: found_units,
    })
}
