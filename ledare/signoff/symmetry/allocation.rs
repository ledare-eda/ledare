// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Per-card current attribution for the symmetry check's wiring drops,
//! scoped to PDK resistors and PDK capacitors (MOSFETs and diodes keep the
//! prior equal-share allocation unchanged):
//!
//! - **Parallel schematic passives (`A+B`):** each extracted card's
//!   whole-nanometer size is the extraction's typed result's, which the
//!   extraction measured in its own unit of length (extraction.proto's
//!   `Device.size`, `Sizes`), by the card's name (and, for a capacitor, its
//!   ordered flat plate nets `(top, bottom)`). Cards are matched to their
//!   schematic sub-pool, each sub-pool's card count is verified against the
//!   sum of its members' schematic multipliers, and each card takes an equal
//!   share (`amperes / count`) of its own sub-pool's simulated operating-point
//!   current(s).
//! - **Single schematic passive:** a singleton card or multiple unsized cards
//!   of one member need no dimensions and keep equal shares; if a single
//!   member's multiple extracted cards carry differing dimensions, attribution
//!   is refused loudly rather than guessed with a simplified model.
//! - **Unattributable or missing passives** (a card without a size where
//!   parallel passives must be told apart, as of an extracted netlist without
//!   a typed result; mixed sized and unsized cards; unmatched size or
//!   capacitor plate order; a sub-pool whose extracted card count disagrees
//!   with its schematic multiplier sum; or a schematic parallel passive group
//!   with zero extracted cards) are refused loudly via `MirrorError` when
//!   drops solve a net they sit on.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use cell_tree::Tree;
use circuit::devices;
use circuit_rust_proto::ledare::{Device as ProtoDevice, Module, Package, device, module::Body};
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::card;
use net_names::{self as names, LEVELS};
use pdk_rust_proto::ledare::Pdk;
use placed_passives::Drawn;

use crate::Raised;
use crate::compare::ExtractedCard;

/// The kind of a layout device. Only PDK resistors and PDK capacitors are
/// attributed by geometry and plate order; MOSFETs and diodes stay unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeviceKind {
    Mosfet,
    Resistor,
    Capacitor,
    Diode,
}

/// Each extracted passive's width and length in whole nanometres, by its
/// card's name, as an extraction's typed result gives them (`Evidence`).
pub type Sizes = HashMap<String, (i64, i64)>;

/// The sizes of `extraction`'s devices that have one (extraction.proto's
/// `Device.size`, which the extraction writes of each PDK resistor and
/// capacitor in its own unit of length), by their cards' names.
fn sizes(extraction: &Extraction) -> Sizes {
    (extraction.cards.iter())
        .filter_map(|found| match &found.element {
            Some(card::Element::Device(device)) => (device.size.as_option())
                .map(|size| (found.name.clone(), (size.width_nm, size.length_nm))),
            _ => None,
        })
        .collect()
}

/// What the matched groups' comparison reads of a block's extraction and of
/// the cells that it was extracted from: the extracted passives' sizes
/// (`sizes`); each passive card's point, Magic's corner of its device, every
/// one that the extraction's typed result gives of a card's name, in its
/// order (`Extraction.passives`); and, where the cells are given, every
/// strip and top plate that they record where it stands in the top cell,
/// with its placement (`placed_passives::Drawn`), which holds an extracted
/// passive's point (decisions/signoff.md, "The symmetry check reads the
/// cells that its extraction was extracted from, ..."). Of no extraction, a
/// fixture's netlist of text, it is empty.
#[derive(Debug, Default)]
pub struct Evidence {
    sizes: Sizes,
    points: HashMap<String, Vec<(i64, i64)>>,
    drawn: Option<Drawn>,
}

impl Evidence {
    /// The evidence of `extraction`, the typed result of the extraction of
    /// `package`'s top module's layout on `pdk`, where there is one, and of
    /// `cells`, the bytes of the `Library` that it was extracted from, where
    /// they are given: the cells read once, held to be of the top module
    /// and of the PDK, and their units walked.
    ///
    /// # Errors
    ///
    /// A ValueError of cells given without an extraction, or of cells that
    /// don't decode or make no tree (`cell_tree::Refusal`), whose top cell
    /// isn't the top module or whose PDK isn't `pdk`, or with a unit placed
    /// past 64 bits.
    pub fn of(
        extraction: Option<&Extraction>,
        cells: Option<&[u8]>,
        package: &Package,
        pdk: &Pdk,
    ) -> Result<Evidence, Raised> {
        let Some(extraction) = extraction else {
            if cells.is_some() {
                return Err(Raised::new(
                    "ValueError",
                    "the layout's cells are given without the extraction whose points they hold",
                ));
            }
            return Ok(Evidence::default());
        };
        let mut points: HashMap<String, Vec<(i64, i64)>> = HashMap::new();
        for point in &extraction.passives {
            (points.entry(point.device.clone()).or_default()).push((point.x_nm, point.y_nm));
        }
        let drawn = cells.map(|bytes| drawn(bytes, package, pdk)).transpose()?;
        Ok(Evidence {
            sizes: sizes(extraction),
            points,
            drawn,
        })
    }

    /// The extracted passives' sizes, by their cards' names.
    #[must_use]
    pub fn sizes(&self) -> &Sizes {
        &self.sizes
    }

    /// Every point that the extraction gives of the card named `card`, in
    /// its order: none of a card without one, two or more of a name given
    /// twice.
    #[must_use]
    pub fn points(&self, card: &str) -> &[(i64, i64)] {
        self.points.get(card).map_or(&[], Vec::as_slice)
    }

    /// The units that the cells record where they stand, where the cells
    /// are given.
    #[must_use]
    pub fn drawn(&self) -> Option<&Drawn> {
        self.drawn.as_ref()
    }
}

/// The evidence of an extraction's sizes alone, as a test of the comparison
/// gives them.
#[cfg(test)]
impl From<Sizes> for Evidence {
    fn from(sizes: Sizes) -> Evidence {
        Evidence {
            sizes,
            ..Default::default()
        }
    }
}

/// The units of the cells `bytes`, a `Library`'s, of `package`'s top module
/// on `pdk`, as `Evidence::of` reads them; a ValueError, as the matching
/// check's of its library, where they aren't.
fn drawn(bytes: &[u8], package: &Package, pdk: &Pdk) -> Result<Drawn, Raised> {
    let refused = |words: &dyn std::fmt::Display| {
        Raised::new("ValueError", format!("the layout's cells: {words}"))
    };
    let tree = Tree::read(bytes.to_vec()).map_err(|why| refused(&why))?;
    let library = tree.library();
    if library.top != package.top {
        return Err(refused(&format_args!(
            "they are of {}, not of the circuit's top module, {}",
            library.top, package.top
        )));
    }
    if library.pdk != pdk.name {
        return Err(refused(&format_args!(
            "they are drawn on {}, not on {}",
            library.pdk, pdk.name
        )));
    }
    Drawn::of(&tree).map_err(|overflow| refused(&overflow))
}

/// The extracted cells of a PDK and its extracted passives' sizes, which the
/// attribution reads.
#[derive(Clone, Debug)]
pub(crate) struct Sizing<'a> {
    pub(crate) extracted_cells: HashMap<String, String>,
    sizes: &'a Sizes,
}

impl<'a> Sizing<'a> {
    /// The extracted-cell mappings of `pdk` and the passives' sizes of
    /// `sizes`, the extraction's typed result's.
    pub(crate) fn of(pdk: &Pdk, sizes: &'a Sizes) -> Sizing<'a> {
        Sizing {
            extracted_cells: crate::report::extracted_cells(pdk),
            sizes,
        }
    }

    /// The size of the extracted card named `card`, where the typed result
    /// gives one.
    fn size(&self, card: &str) -> Option<DeviceSize> {
        let &(width_nm, length_nm) = self.sizes.get(card)?;
        Some(DeviceSize {
            width_nm,
            length_nm,
        })
    }
}

/// Whole-nanometer passive size used to match extracted cards to schematic devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct DeviceSize {
    width_nm: i64,
    length_nm: i64,
}

impl DeviceSize {
    fn describe(self) -> String {
        format!(
            "{} by {} um",
            format_um::format_um(self.width_nm),
            format_um::format_um(self.length_nm)
        )
    }
}

/// Attribution result for one extracted card: which schematic device flat names
/// supply its current and how many identical cards share their sum (`amperes / copies`).
#[derive(Clone, Debug)]
pub(crate) struct CardAllocation {
    pub(crate) members: HashSet<String>,
    pub(crate) copies: usize,
}

/// Result of attributing extracted cards against a schematic package: one
/// per-card allocation (or deferred error) aligned with `cards`, plus deferred
/// per-net errors for any schematic parallel passive group with zero extracted
/// cards.
pub(crate) struct Allocation {
    pub(crate) cards: Vec<Result<CardAllocation, Rc<str>>>,
    pub(crate) net_errors: HashMap<String, Rc<str>>,
}

/// Schematic device metadata in the flat netlist.
#[derive(Clone, Debug)]
struct SchematicInfo {
    kind: DeviceKind,
    size: Option<DeviceSize>,
    multiplier: i32,
    /// For a capacitor, its flat `(top, bottom)` plate nets in order.
    cap_ends: Option<(String, String)>,
}

/// Key identifying a distinguishable schematic passive sub-pool inside a `net_names::matched` group.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SubPoolKey {
    Capacitor {
        ends: (String, String),
        size: Option<DeviceSize>,
    },
    Resistor(Option<DeviceSize>),
}

impl SubPoolKey {
    fn describe(&self) -> String {
        match self {
            SubPoolKey::Capacitor {
                ends: (a, b),
                size: Some(sz),
            } => format!("plates ({a}, {b}), {}", sz.describe()),
            SubPoolKey::Capacitor {
                ends: (a, b),
                size: None,
            } => format!("plates ({a}, {b})"),
            SubPoolKey::Resistor(Some(sz)) => sz.describe(),
            SubPoolKey::Resistor(None) => "no size".to_string(),
        }
    }
}

/// A net's binding in the flat hierarchy walk (mirroring `net_names::Binding`).
#[derive(Clone, Copy, Debug)]
struct Binding<'a> {
    prefix: usize,
    net: &'a str,
}

impl Binding<'_> {
    fn flat(self, path: &str) -> String {
        format!("{}{}", &path[..self.prefix], self.net)
    }
}

struct Frame<'a> {
    module: &'a Module,
    prefix: usize,
    outer: HashMap<&'a str, Binding<'a>>,
    next: usize,
}

fn bound<'a>(frame: &Frame<'a>, net: &'a str) -> Binding<'a> {
    frame.outer.get(net).copied().unwrap_or(Binding {
        prefix: frame.prefix,
        net,
    })
}

/// Extracts schematic kind, whole-nm size, multiplier, and (for capacitors)
/// ordered flat plate nets for every layout device in `package`'s hierarchy,
/// keyed by its flat netlist name.
fn schematic_info(package: &Package) -> Result<HashMap<String, SchematicInfo>, Raised> {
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
    let outer = top
        .ports
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                Binding {
                    prefix: 0,
                    net: &p.name,
                },
            )
        })
        .collect();
    let mut found = HashMap::new();
    let mut prefix = String::new();
    let mut active: HashSet<*const Module> = HashSet::new();
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut entering = Some(Frame {
        module: top,
        prefix: 0,
        outer,
        next: 0,
    });
    loop {
        if let Some(frame) = entering.take() {
            if stack.len() >= LEVELS || !active.insert(std::ptr::from_ref(frame.module)) {
                return Err(Raised::new(
                    "RecursionError",
                    "maximum recursion depth exceeded",
                ));
            }
            let Some(Body::Netlist(netlist)) = &frame.module.body else {
                return Err(Raised::new(
                    names::NAMES_ERROR,
                    format!("{} has no netlist", frame.module.name),
                ));
            };
            for device in &netlist.devices {
                let flat_name = format!("{}{}", &prefix[..frame.prefix], device.name);
                if let Some(info) = device_info(device, &frame, &prefix)? {
                    found.insert(flat_name, info);
                }
            }
            stack.push(frame);
        }
        let Some(frame) = stack.last_mut() else {
            return Ok(found);
        };
        let Some(Body::Netlist(netlist)) = &frame.module.body else {
            unreachable!("a frame on the stack has a netlist");
        };
        let Some(instance) = netlist.instances.get(frame.next) else {
            let done = stack.pop().expect("the frame above");
            active.remove(&std::ptr::from_ref(done.module));
            if let Some(parent) = stack.last() {
                prefix.truncate(parent.prefix);
            }
            continue;
        };
        frame.next += 1;
        let inner = module(&instance.module)?;
        let frame = &*frame;
        let outer = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), bound(frame, &c.net)))
            .collect();
        prefix.push_str(&names::inside(&instance.name, ""));
        entering = Some(Frame {
            module: inner,
            prefix: prefix.len(),
            outer,
            next: 0,
        });
    }
}

/// Converts a schematic protobuf `Device` into its `SchematicInfo`, matching every
/// `device::Kind` variant explicitly.
fn device_info(
    device: &ProtoDevice,
    frame: &Frame<'_>,
    prefix: &str,
) -> Result<Option<SchematicInfo>, Raised> {
    let Some(kind) = &device.kind else {
        return Ok(None);
    };
    match kind {
        device::Kind::Mosfet(m) => Ok(Some(SchematicInfo {
            kind: DeviceKind::Mosfet,
            size: None,
            multiplier: m.multiplier,
            cap_ends: None,
        })),
        device::Kind::PdkResistor(r) => {
            let size = (r.width_nm > 0 && r.length_nm > 0).then_some(DeviceSize {
                width_nm: r.width_nm,
                length_nm: r.length_nm,
            });
            Ok(Some(SchematicInfo {
                kind: DeviceKind::Resistor,
                size,
                multiplier: r.multiplier,
                cap_ends: None,
            }))
        }
        device::Kind::PdkCapacitor(c) => {
            let size = (c.width_nm > 0 && c.length_nm > 0).then_some(DeviceSize {
                width_nm: c.width_nm,
                length_nm: c.length_nm,
            });
            let terminals = devices::terminals(device)
                .map_err(|unsupported| Raised::new("ValueError", unsupported.0))?;
            let flat_nets: Vec<String> = terminals
                .iter()
                .map(|(_, net)| bound(frame, net).flat(prefix))
                .collect();
            let cap_ends = match flat_nets.as_slice() {
                [a, b] => Some((a.clone(), b.clone())),
                _ => None,
            };
            Ok(Some(SchematicInfo {
                kind: DeviceKind::Capacitor,
                size,
                multiplier: c.multiplier,
                cap_ends,
            }))
        }
        device::Kind::PdkDiode(_) => Ok(Some(SchematicInfo {
            kind: DeviceKind::Diode,
            size: None,
            multiplier: 1,
            cap_ends: None,
        })),
        device::Kind::IdealResistor(_)
        | device::Kind::IdealCapacitor(_)
        | device::Kind::IdealInductor(_)
        | device::Kind::VoltageSource(_)
        | device::Kind::CurrentSource(_)
        | device::Kind::Vcvs(_)
        | device::Kind::Vccs(_)
        | device::Kind::Switch(_) => Ok(None),
    }
}

/// Computes the per-card current allocation (or deferred refusal reason) for
/// every extracted card matched in `cards`, and validates every schematic
/// parallel passive group (including groups with zero matched extracted cards,
/// whose errors are deferred by flat net until drops solve one of their nets).
pub(crate) fn allocate_cards(
    cards: &[ExtractedCard],
    package: &Package,
    sizing: &Sizing,
) -> Result<Allocation, Raised> {
    let schematic = schematic_info(package)?;
    let mut by_group: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut group_at: HashMap<&str, usize> = HashMap::new();
    for (idx, card) in cards.iter().enumerate() {
        let slot = *group_at.entry(card.name.as_str()).or_insert_with(|| {
            by_group.push((card.name.as_str(), Vec::new()));
            by_group.len() - 1
        });
        by_group[slot].1.push(idx);
    }

    // Seed validation from the schematic's own parallel groups (the exact pool
    // keys that `net_names::matched` uses) so a parallel passive group with zero
    // extracted cards is still caught and deferred to every flat net it sits on.
    let (mosfets, diodes) = (names::mosfet_cells(package), names::diode_cells(package));
    let mut schematic_groups: HashMap<names::Key, Vec<names::Device>> = HashMap::new();
    for device in names::schematic_devices(package)? {
        schematic_groups
            .entry(device.key(&mosfets, &diodes))
            .or_default()
            .push(device);
    }
    let mut missing_groups: BTreeMap<String, (Vec<String>, BTreeSet<String>)> = BTreeMap::new();
    for mut devices in schematic_groups.into_values() {
        if devices.len() <= 1 {
            continue;
        }
        devices.sort_by(|a, b| a.name.cmp(&b.name));
        let members: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
        let group_name = members.join("+");
        if group_at.contains_key(group_name.as_str()) {
            continue;
        }
        // MOSFETs and diodes keep the prior behavior unchanged.
        let all_non_passive = members.iter().all(|m| {
            schematic.get(m).is_some_and(|info| {
                !matches!(info.kind, DeviceKind::Resistor | DeviceKind::Capacitor)
            })
        });
        if all_non_passive {
            continue;
        }
        let nets: BTreeSet<String> = devices
            .iter()
            .flat_map(|d| d.nets.iter().take(3).cloned())
            .collect();
        missing_groups.insert(group_name, (members, nets));
    }

    let mut net_errors: HashMap<String, Rc<str>> = HashMap::new();
    for (group_name, (members, nets)) in missing_groups {
        let reason: Rc<str> =
            missing_parallel_group_error(&group_name, &members, &schematic).into();
        for net in nets {
            net_errors.entry(net).or_insert_with(|| Rc::clone(&reason));
        }
    }

    let mut out: Vec<Option<Result<CardAllocation, Rc<str>>>> = vec![None; cards.len()];
    for (group_name, indices) in by_group {
        match attribute_group(group_name, &indices, cards, &schematic, sizing) {
            Ok(allocations) => {
                for (idx, alloc) in indices.into_iter().zip(allocations) {
                    out[idx] = Some(Ok(alloc));
                }
            }
            Err(why) => {
                let reason: Rc<str> = why.into();
                for idx in indices {
                    out[idx] = Some(Err(Rc::clone(&reason)));
                }
            }
        }
    }
    Ok(Allocation {
        cards: out
            .into_iter()
            .map(|slot| slot.expect("every card belongs to one group"))
            .collect(),
        net_errors,
    })
}

/// Builds the deferred refusal message for a schematic parallel passive group
/// that has zero matched cards in the extracted netlist.
fn missing_parallel_group_error(
    group_name: &str,
    members: &[String],
    schematic: &HashMap<String, SchematicInfo>,
) -> String {
    let mut kinds: Vec<DeviceKind> = Vec::with_capacity(members.len());
    let mut expected: usize = 0;
    for m in members {
        let Some(info) = schematic.get(m) else {
            return format!("cannot attribute {group_name}: schematic has no device {m}");
        };
        kinds.push(info.kind);
        if info.multiplier <= 0 {
            return format!(
                "cannot attribute {group_name}: {m} has non-positive multiplier {}",
                info.multiplier
            );
        }
        let Some(sum) = expected.checked_add(info.multiplier as usize) else {
            return format!("cannot attribute {group_name}: multiplier sum overflow");
        };
        expected = sum;
    }
    if kinds.iter().any(|&k| k != kinds[0]) {
        return format!("cannot attribute {group_name}: parallel devices have mixed device kinds");
    }
    let unit_word = if expected == 1 { "unit" } else { "units" };
    format!(
        "cannot attribute {group_name}: {} have {expected} {unit_word} in the schematic, \
         but 0 in the extracted netlist",
        members.join(", ")
    )
}

/// Computes per-card attribution for one `net_names::matched` group (a single device or `A+B`).
fn attribute_group(
    group_name: &str,
    indices: &[usize],
    cards: &[ExtractedCard],
    schematic: &HashMap<String, SchematicInfo>,
    sizing: &Sizing,
) -> Result<Vec<CardAllocation>, String> {
    let members = &cards[indices[0]].members;
    let mut kinds: Vec<DeviceKind> = Vec::with_capacity(members.len());
    for m in members {
        let Some(info) = schematic.get(m) else {
            return Err(format!(
                "cannot attribute {group_name}: schematic has no device {m}"
            ));
        };
        kinds.push(info.kind);
    }
    let kind = kinds[0];
    if kinds.iter().any(|&k| k != kind) {
        return Err(format!(
            "cannot attribute {group_name}: parallel devices have mixed device kinds"
        ));
    }

    // MOSFETs and diodes keep the prior equal-share allocation unchanged.
    if !matches!(kind, DeviceKind::Resistor | DeviceKind::Capacitor) {
        let all: HashSet<String> = members.iter().cloned().collect();
        return Ok(vec![
            CardAllocation {
                members: all,
                copies: indices.len(),
            };
            indices.len()
        ]);
    }

    // A singleton passive card needs no dimensions: no split and no parallel members.
    if members.len() == 1 && indices.len() == 1 {
        let single: HashSet<String> = [members[0].clone()].into();
        return Ok(vec![CardAllocation {
            members: single,
            copies: 1,
        }]);
    }

    let schematic_cell = &cards[indices[0]].extracted.cell;
    let parsed_sizes: Vec<Option<DeviceSize>> = (indices.iter())
        .map(|&idx| sizing.size(&cards[idx].extracted.name))
        .collect();
    // A size that the typed result gives is above 0 in each dimension, or
    // it tells no member apart: refused, as a size that it lacks is.
    let not_positive = (indices.iter().zip(&parsed_sizes)).find_map(|(&idx, size)| {
        size.filter(|size| size.width_nm <= 0 || size.length_nm <= 0)
            .map(|size| (idx, size))
    });
    if let Some((idx, size)) = not_positive {
        return Err(format!(
            "cannot attribute {group_name}: extracted card {} ({schematic_cell}) has a size of \
             {} by {} nm in the extraction's typed result, where a size is above 0",
            cards[idx].extracted.name, size.width_nm, size.length_nm
        ));
    }

    let known_count = parsed_sizes.iter().filter(|s| s.is_some()).count();
    if known_count > 0 && known_count < parsed_sizes.len() {
        let missing = indices
            .iter()
            .zip(&parsed_sizes)
            .find_map(|(&idx, s)| {
                s.is_none()
                    .then(|| format!("{} has no size", cards[idx].extracted.name))
            })
            .unwrap_or_default();
        return Err(format!(
            "cannot attribute {group_name}: some extracted cards have sizes and others do not ({missing})"
        ));
    }

    // Multiple cards of one schematic passive: unsized cards (e.g. synthetic fixtures)
    // and uniform-size cards split equally; differing card sizes within one device
    // are refused rather than guessed with a simplified model.
    if members.len() == 1 {
        let single: HashSet<String> = [members[0].clone()].into();
        if known_count == parsed_sizes.len() {
            let distinct: BTreeSet<DeviceSize> = parsed_sizes.iter().flatten().copied().collect();
            if distinct.len() > 1 {
                let listed: Vec<String> = distinct.into_iter().map(DeviceSize::describe).collect();
                return Err(format!(
                    "cannot attribute {group_name}: extracted cards differ in size ({}); \
                     model-based current splitting across unequal cards of one device isn't supported",
                    listed.join(", ")
                ));
            }
        }
        return Ok(vec![
            CardAllocation {
                members: single,
                copies: indices.len(),
            };
            indices.len()
        ]);
    }

    // Parallel schematic passives (A+B): partition schematic members into
    // distinguishable sub-pools by size and, for capacitors, ordered flat plate nets.
    let mut subpools: BTreeMap<SubPoolKey, Vec<String>> = BTreeMap::new();
    for m in members {
        let info = &schematic[m];
        let key = match kind {
            DeviceKind::Capacitor => {
                let Some(ends) = info.cap_ends.clone() else {
                    return Err(format!(
                        "cannot attribute {group_name}: capacitor {m} has no plate nets"
                    ));
                };
                SubPoolKey::Capacitor {
                    ends,
                    size: info.size,
                }
            }
            DeviceKind::Resistor => SubPoolKey::Resistor(info.size),
            DeviceKind::Mosfet | DeviceKind::Diode => unreachable!("handled above"),
        };
        subpools.entry(key).or_default().push(m.clone());
    }

    // Cards without sizes, which parallel passives can't be told apart
    // without, whether or not the schematic's sizes differ.
    if known_count == 0 {
        return Err(format!(
            "cannot attribute {group_name}: extracted card {} ({schematic_cell}) has no size \
             in the extraction's typed result",
            cards[indices[0]].extracted.name
        ));
    }

    if let Some(missing) = members.iter().find(|m| schematic[*m].size.is_none()) {
        return Err(format!(
            "cannot attribute {group_name}: schematic device {missing} has no dimensions"
        ));
    }

    let sizes: Vec<DeviceSize> = parsed_sizes.into_iter().flatten().collect();

    assign_subpools(
        group_name, indices, cards, schematic, &subpools, kind, &sizes,
    )
}

/// Assigns each card in `indices` to its exact schematic passive sub-pool in `subpools`,
/// refusing any card matching no sub-pool and any sub-pool whose extracted card count
/// disagrees with the sum of its members' schematic multipliers.
fn assign_subpools(
    group_name: &str,
    indices: &[usize],
    cards: &[ExtractedCard],
    schematic: &HashMap<String, SchematicInfo>,
    subpools: &BTreeMap<SubPoolKey, Vec<String>>,
    kind: DeviceKind,
    sizes: &[DeviceSize],
) -> Result<Vec<CardAllocation>, String> {
    let mut bucket: BTreeMap<SubPoolKey, Vec<usize>> = BTreeMap::new();
    for (pos, &idx) in indices.iter().enumerate() {
        let size = Some(sizes[pos]);
        let key = match kind {
            DeviceKind::Capacitor => SubPoolKey::Capacitor {
                ends: card_cap_ends(&cards[idx], group_name)?,
                size,
            },
            DeviceKind::Resistor => SubPoolKey::Resistor(size),
            DeviceKind::Mosfet | DeviceKind::Diode => unreachable!("handled above"),
        };
        if !subpools.contains_key(&key) {
            let expected: Vec<String> = subpools.keys().map(SubPoolKey::describe).collect();
            return Err(format!(
                "cannot attribute {group_name}: extracted card {} ({}, {}) matches no schematic member (schematic has {})",
                cards[idx].extracted.name,
                cards[idx].extracted.cell,
                key.describe(),
                expected.join(", ")
            ));
        }
        bucket.entry(key).or_default().push(pos);
    }

    let mut allocations: Vec<Option<CardAllocation>> = vec![None; indices.len()];
    for (key, pool_members) in subpools {
        let mut expected: usize = 0;
        for m in pool_members {
            let mult = schematic[m].multiplier;
            if mult <= 0 {
                return Err(format!(
                    "cannot attribute {group_name}: {m} has non-positive multiplier {mult}"
                ));
            }
            expected = expected
                .checked_add(mult as usize)
                .ok_or_else(|| format!("cannot attribute {group_name}: multiplier sum overflow"))?;
        }
        let positions = bucket.get(key).map(Vec::as_slice).unwrap_or(&[]);
        if positions.len() != expected {
            let verb = if pool_members.len() > 1 {
                "have"
            } else {
                "has"
            };
            let unit_word = if expected == 1 { "unit" } else { "units" };
            return Err(format!(
                "cannot attribute {group_name}: {} ({}) {verb} {expected} {unit_word} in the schematic, \
                 but {} in the extracted netlist",
                pool_members.join(", "),
                key.describe(),
                positions.len()
            ));
        }
        let set: HashSet<String> = pool_members.iter().cloned().collect();
        let copies = positions.len();
        for &pos in positions {
            allocations[pos] = Some(CardAllocation {
                members: set.clone(),
                copies,
            });
        }
    }
    Ok(allocations.into_iter().map(Option::unwrap).collect())
}

fn card_cap_ends(card: &ExtractedCard, group_name: &str) -> Result<(String, String), String> {
    match card.extracted.nets.as_slice() {
        [a, b] => Ok((a.clone(), b.clone())),
        other => Err(format!(
            "cannot attribute {group_name}: extracted capacitor card {} has {} terminals, expected 2",
            card.extracted.name,
            other.len()
        )),
    }
}
