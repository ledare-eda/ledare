// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The places of a block's MOSFET fingers and the units of an extracted block's
//! varying devices, ported from `ledare/layout/places.py` (proposal
//! `docs/proposals/done/block_under_test_in_rust.md`, step 1a).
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
//! further, to Python's recursion limit: deliberately, as the shared net-name
//! walk in `ledare/circuit/net_names.rs` (which DUT units call through
//! `net_names::walk_schematic_with_paths`, and the extraction tool and
//! sign-off's symmetry check call through `net_names::schematic_devices` and
//! `net_names::dummy_devices`) and the drawing program
//! (ledare/layout/draw/row_cells.rs's `LEVELS`) refuse one
//! (docs/proposals/done/block_under_test_in_rust.md, "What it doesn't carry
//! over"). Circuit validation itself takes deeper hierarchies. No block or
//! fixture of this repository's spec checks nests near it, the longest chain of
//! children being three targets; a block under test reaches it only where a
//! test draws and extracts a shallower circuit than the block's schematic with
//! the same flat netlist, and its check then fails with that error.
//!
//! `TypedDeviceCard` and `extracted_cells` compute again what other crates
//! compute, without copying them, and are left for later (the proposal's "Left
//! for later").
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
//! - [`pools`]: every PDK resistor, capacitor and diode of the schematic by
//!   its key, with the extracted cards of the key, of which a reading of a
//!   terminal takes the cards of a device that is its key's only one
//!   (proposals/done/names_and_terminals.md, "Whose card a passive's is").

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use buffa::{EnumValue, MessageField};
pub use cell_box::{BboxError, bbox};
pub use cell_tree::{Refusal as CellTreeRefusal, Tree};
use circuit_rust_proto::ledare::{
    Cards, Device, Module, Package, Polarity as ProtoPolarity, cards, device, module,
};
use compile_rust_proto::ledare::sim as compile;
use extraction_rust_proto::ledare::{Extraction, extraction};
use fingers::Found;
pub use geometry::Rect;
use net_names::Raised;
use pdk_rust_proto::ledare::{LayoutRules, Pdk};
/// The drawn cells' strips and plates, which [`place_cards`] reads.
pub use placed_passives::Drawn;
use placed_passives::Holding;
use quantity_rust_proto::ledare::Quantity;
use rect_index::PointLookup;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use tree_fingers::FingerError;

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

/// A point of each passive's card, its device's corner, by card name, from
/// an extraction's typed result (`extraction.proto`'s `passives`; last entry
/// wins, as [`points_of`]).
pub fn passive_points_of(extraction: &Extraction) -> BTreeMap<String, (i64, i64)> {
    extraction
        .passives
        .iter()
        .map(|p| (p.device.clone(), (p.x_nm, p.y_nm)))
        .collect()
}

/// Each extracted diode's junction, `(area_nm2, perimeter_nm)`, by card name,
/// from an extraction's typed result (`extraction.proto`'s
/// `Device.junction`), where it recorded one (last entry wins, as
/// [`sizes_of`]).
pub fn junctions_of(extraction: &Extraction) -> BTreeMap<String, (i64, i64)> {
    extraction
        .cards
        .iter()
        .filter_map(|card| match card.element.as_ref() {
            Some(extraction::card::Element::Device(device)) => device
                .junction
                .as_option()
                .map(|j| (card.name.clone(), (j.area_nm2, j.perimeter_nm))),
            Some(
                extraction::card::Element::Resistor(_)
                | extraction::card::Element::Capacitor(_)
                | extraction::card::Element::Comment(_),
            )
            | None => None,
        })
        .collect()
}

/// Each placed block's pin `pins` of an extraction's typed result
/// (`extraction.proto`'s `pins`), as the fixture's annotations carry it
/// (`compile.proto`'s `PlacedPin`, which is wire-identical to it), in its
/// order.
pub fn placed_pins_proto(pins: &[extraction::Pin]) -> Vec<compile::PlacedPin> {
    pins.iter()
        .map(|pin| compile::PlacedPin {
            instance: pin.instance.clone(),
            pin: pin.pin.clone(),
            points: (pin.points.iter())
                .map(|point| compile::PinPoint {
                    shape: point.shape,
                    x_nm: point.x_nm,
                    y_nm: point.y_nm,
                    nodes: (point.nodes.iter())
                        .map(|node| compile::NodeWeight {
                            node: node.node.clone(),
                            weight: node.weight,
                            ..Default::default()
                        })
                        .collect(),
                    unbound: point.unbound.clone(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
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
/// dummies that the cells report (`places.py`'s `drawn`); `rules` are the
/// PDK's layout rules, which the fingers are recognised by.
pub fn drawn(tree: &Tree, package: &Package, rules: &LayoutRules) -> Result<Vec<Place>, Error> {
    let polarity = polarities(package);
    let found = tree_fingers::of_tree(tree, package, rules)?;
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
/// device's channel point in `points` (`places.py`'s `extracted`): of each
/// point, the recognised fingers whose channels hold it, by their lookup
/// (`rect_index::PointLookup`); `rules` are the PDK's layout rules, which
/// the fingers are recognised by.
pub fn extracted(
    cards: &Cards,
    tree: &Tree,
    package: &Package,
    rules: &LayoutRules,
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
    let found = tree_fingers::of_tree(tree, package, rules)?;
    let mut cell_box: Option<Rect> = None;
    let mut problems: Vec<String> = Vec::new();
    let mut places: Vec<Place> = Vec::new();
    let mut taken: HashMap<usize, String> = HashMap::new();
    // Each finger's channel, by its place among the recognised fingers.
    let channels = PointLookup::new(found.iter().map(|finger| finger.channel).collect());
    let mut holding: Vec<usize> = Vec::new();

    for (name, device) in &devices {
        let Some(&(x, y)) = points.get(name) else {
            problems.push(format!(
                "{name} ({}): the netlist has no point of it",
                device.describe()
            ));
            continue;
        };
        channels.holding((x, y), &mut holding);
        let &[index] = holding.as_slice() else {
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
        let finger = &found[index];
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

/// `places.py`'s `_size`.
fn format_size(width_nm: i64, length_nm: i64) -> String {
    format!(
        "{} by {} um",
        format_um::format_um(width_nm),
        format_um::format_um(length_nm)
    )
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

    let walked = net_names::walk_schematic_with_paths(package).map_err(Error::Names)?;

    let mut found: Vec<Unit> = Vec::new();
    {
        let mut cells: HashMap<&str, &str> = HashMap::new();
        for entry in &walked.devices {
            cells.insert(entry.path.as_str(), entry.device.cell.as_str());
        }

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
    }

    if let Some(err) = walked.no_netlist {
        return Err(Error::Names(err));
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

    for entry in walked.devices {
        let passive = match &entry.message.kind {
            Some(device::Kind::PdkCapacitor(cap)) => {
                if !varying.contains(cap.cell.as_str()) {
                    continue;
                }
                let key = PoolKey {
                    kind: PassiveKind::Capacitor,
                    cell: cap.cell.clone(),
                    nets: entry.device.nets,
                    width_nm: cap.width_nm,
                    length_nm: cap.length_nm,
                };
                SchematicPassive {
                    path: entry.path,
                    flat_name: entry.device.name,
                    key,
                    multiplier: cap.multiplier,
                }
            }
            Some(device::Kind::PdkResistor(res)) => {
                if !varying.contains(res.cell.as_str()) {
                    continue;
                }
                let [a, b, body]: [String; 3] =
                    entry.device.nets.try_into().map_err(|nets: Vec<String>| {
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
                    path: entry.path,
                    flat_name: entry.device.name,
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

/// What a PDK resistor, capacitor or diode is, of the schematic and of the
/// extracted cards alike: a passive's [`PoolKey`], or a diode's cell, its
/// anode's and its cathode's nets in that order, and its junction's area and
/// perimeter.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum CardKey {
    Passive(PoolKey),
    Diode {
        cell: String,
        nets: Vec<String>,
        area_nm2: i64,
        perimeter_nm: i64,
    },
}

impl CardKey {
    /// The key in words, as a passive's pool's refusals name it, and a
    /// diode's with its junction: `diode_pw2nd on vss g, 1 um2 and 4 um`.
    fn describe(&self) -> String {
        match self {
            CardKey::Passive(key) => key.describe(),
            CardKey::Diode {
                cell,
                nets,
                area_nm2,
                perimeter_nm,
            } => format!(
                "{cell} on {}, {} um2 and {} um",
                nets.join(" "),
                python_format::format_g(python_format::true_divide(*area_nm2, 1_000_000)),
                format_um::format_um(*perimeter_nm),
            ),
        }
    }
}

/// The PDK resistors, capacitors or diodes of a block's schematic of one
/// key and the extracted cards of that key (`compile.proto`'s `Pool`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pool {
    /// The schematic devices, by their paths (`"R1"`, `"X1/R1"`), sorted.
    pub devices: Vec<String>,
    /// The cards, by their names, in the netlist's order.
    pub cards: Vec<String>,
    /// The key in words.
    pub key: String,
    /// Each card's device by its place, in `cards`' order, "" of a card that
    /// has none ([`placed`]); empty of a pool of a diode.
    pub placed: Vec<String>,
}

impl Pool {
    /// Encodes this pool as `ledare.sim.Pool`.
    pub fn to_proto(&self) -> compile::Pool {
        compile::Pool {
            devices: self.devices.clone(),
            cards: self.cards.clone(),
            key: self.key.clone(),
            placed: self.placed.clone(),
            ..Default::default()
        }
    }
}

/// The ends of a resistor's `nets`, either way round, and its body: its
/// key's nets; a ValueError as Python's unpacking gave one where it has
/// other than three.
fn resistor_nets(nets: Vec<String>) -> Result<Vec<String>, Error> {
    let [a, b, body]: [String; 3] = nets.try_into().map_err(|nets: Vec<String>| {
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
    Ok(vec![e0, e1, body])
}

/// Every PDK resistor, capacitor and diode of `package`, the schematic of the
/// extracted netlist's `cards`, by its key, with the cards of its key, of
/// every cell, varying or not: a pool of one device is that device's, every
/// card of its key its unit; a pool of several says which cards are theirs
/// and nothing of which is whose (proposals/done/names_and_terminals.md, "Whose
/// card a passive's is"). A passive's key is its cell, its nets in the flat
/// netlist, a resistor's ends either way round and its body, a capacitor's
/// plates in their order, and its width and length; a diode's is its cell,
/// its anode's and its cathode's nets in that order, and its junction's area
/// and perimeter, which a schematic diode's width and length give. A card is
/// keyed by the same, of its typed size (`sizes`, by card name) or junction
/// (`junctions`), its cell a capacitor's extracted cell's class's: a card of
/// none, or of a key that no schematic device has, is in no pool, and a pool
/// may have no card. It refuses nothing that the extraction decides: a
/// reading of a terminal refuses a device of a pool of several, or whose
/// pool's cards aren't its units, by the pool. The pools are in the order of
/// their first devices.
///
/// # Errors
///
/// The walk's refusals (`net_names`), a module without a netlist among
/// them, a resistor of other than three nets, and a diode's junction past
/// an i64.
pub fn pools(
    cards: &Cards,
    package: &Package,
    pdk: &Pdk,
    sizes: &BTreeMap<String, (i64, i64)>,
    junctions: &BTreeMap<String, (i64, i64)>,
) -> Result<Vec<Pool>, Error> {
    let kinds = passive_kinds(pdk);
    let diodes: HashSet<&str> = pdk.diode_classes.iter().map(|d| d.cell.as_str()).collect();
    let mut by_key: HashMap<CardKey, Pool> = HashMap::new();
    for entry in net_names::schematic_devices_with_paths(package).map_err(Error::Names)? {
        let key = match &entry.message.kind {
            Some(device::Kind::PdkResistor(res)) => CardKey::Passive(PoolKey {
                kind: PassiveKind::Resistor,
                cell: res.cell.clone(),
                nets: resistor_nets(entry.device.nets)?,
                width_nm: res.width_nm,
                length_nm: res.length_nm,
            }),
            Some(device::Kind::PdkCapacitor(cap)) => CardKey::Passive(PoolKey {
                kind: PassiveKind::Capacitor,
                cell: cap.cell.clone(),
                nets: entry.device.nets,
                width_nm: cap.width_nm,
                length_nm: cap.length_nm,
            }),
            Some(device::Kind::PdkDiode(diode)) => {
                let area_nm2 = diode.width_nm.checked_mul(diode.length_nm);
                let perimeter_nm = diode
                    .width_nm
                    .checked_add(diode.length_nm)
                    .and_then(|sum| sum.checked_mul(2));
                let (Some(area_nm2), Some(perimeter_nm)) = (area_nm2, perimeter_nm) else {
                    return Err(Error::Overflow);
                };
                CardKey::Diode {
                    cell: diode.cell.clone(),
                    nets: entry.device.nets,
                    area_nm2,
                    perimeter_nm,
                }
            }
            Some(
                device::Kind::Mosfet(_)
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
        let described = key.describe();
        by_key
            .entry(key)
            .or_insert_with(|| Pool {
                devices: Vec::new(),
                cards: Vec::new(),
                key: described,
                placed: Vec::new(),
            })
            .devices
            .push(entry.path);
    }
    if by_key.is_empty() {
        return Ok(Vec::new());
    }
    let mut extracted_cells: HashMap<&str, &str> = HashMap::new();
    for cap in &pdk.capacitor_classes {
        if !cap.extracted_cell.is_empty() {
            extracted_cells.insert(cap.extracted_cell.as_str(), cap.cell.as_str());
        }
    }
    let flat_nets = net_names::flat_nets(package).map_err(Error::Names)?;
    let typed_cards = device_cards(cards);
    for card in net_names::extracted_devices(&typed_cards, &flat_nets).map_err(Error::Names)? {
        let cell = extracted_cells
            .get(card.cell.as_str())
            .map_or_else(|| card.cell.clone(), |cell| (*cell).to_string());
        let key = if diodes.contains(cell.as_str()) {
            let (Some(&(area_nm2, perimeter_nm)), 2) = (junctions.get(&card.name), card.nets.len())
            else {
                continue;
            };
            CardKey::Diode {
                cell,
                nets: card.nets,
                area_nm2,
                perimeter_nm,
            }
        } else {
            let Some(&kind) = kinds.get(cell.as_str()) else {
                continue;
            };
            let Some(&(width_nm, length_nm)) = sizes.get(&card.name) else {
                continue;
            };
            let nets = match kind {
                PassiveKind::Resistor if card.nets.len() == 3 => resistor_nets(card.nets)?,
                PassiveKind::Capacitor if card.nets.len() == 2 => card.nets,
                PassiveKind::Resistor | PassiveKind::Capacitor => continue,
            };
            CardKey::Passive(PoolKey {
                kind,
                cell,
                nets,
                width_nm,
                length_nm,
            })
        };
        if let Some(pool) = by_key.get_mut(&key) {
            pool.cards.push(card.name);
        }
    }
    let mut found: Vec<Pool> = Vec::with_capacity(by_key.len());
    for (key, mut pool) in by_key {
        pool.devices.sort();
        // A passive's cards have places, none yet ([`place_cards`]); a
        // diode's none.
        if matches!(key, CardKey::Passive(_)) {
            pool.placed = vec![String::new(); pool.cards.len()];
        }
        found.push(pool);
    }
    found.sort_by(|a, b| a.devices.cmp(&b.devices));
    Ok(found)
}

/// Each card of a passive's pool of `pools` given its device by its place
/// (`Pool.placed`, which [`pools`] gives a passive's pool and not a diode's),
/// in its pool's order of cards: of the pool's devices, the one whose strip
/// or top plate of the drawn cells, `drawn` (`placed_passives::Drawn`),
/// holds the card's point, `points` (`Extraction.passives`), Magic's lower
/// left corner of its device, held as a rectangle holds its own lower left
/// corner (`Drawn::holding`); "" of a card with no point, whose point no
/// unit or more than one holds, or a unit of a device of another pool
/// (proposals/done/names_and_terminals.md, "Whose card a passive's is"). It
/// refuses nothing: a reading of a terminal of a pool of several refuses a
/// card of its pool without a device by its place, naming it, and nothing
/// else reads it. Monte Carlo's dealing (`units`) and the matching test read
/// no place.
pub fn place_cards(pools: &mut [Pool], drawn: &Drawn, points: &BTreeMap<String, (i64, i64)>) {
    for pool in pools.iter_mut().filter(|pool| !pool.placed.is_empty()) {
        let found = drawn.holding(
            (pool.cards.iter()).map(|card| points.get(card).copied()),
            |device| pool.devices.iter().any(|own| own == device),
        );
        pool.placed = (found.into_iter())
            .map(|held| match held {
                Holding::Held(unit) => drawn.units()[unit].placed.device.clone(),
                Holding::Missing
                | Holding::Outside
                | Holding::Several(_)
                | Holding::Elsewhere(_) => String::new(),
            })
            .collect();
    }
}

/// Encodes `pools` as `ledare.sim.Pool`s.
pub fn pools_proto(pools: &[Pool]) -> Vec<compile::Pool> {
    pools.iter().map(Pool::to_proto).collect()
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
    rules: &LayoutRules,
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
        return extracted(cards, tree, package, rules, points);
    }
    if dut.name != package.top {
        return Err(Error::WrongBlock {
            block: dut.name.clone(),
            module: package.top.clone(),
        });
    }
    check_cell_top(tree, package)?;
    drawn(tree, package, rules)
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
    let found_places = attach_places(dut, tree, package, &pdk.layout, points)?;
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
