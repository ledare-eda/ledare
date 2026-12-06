// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Per-card current attribution for the symmetry check's wiring drops,
//! scoped to PDK resistors and PDK capacitors (MOSFETs and diodes keep the
//! prior equal-share allocation unchanged):
//!
//! - **Parallel schematic passives (`A+B`):** on a configured PDK (or whenever
//!   schematic sizes differ), each extracted card's whole-nanometer geometry is
//!   read from its SPICE parameters per the PDK descriptor, in the netlists'
//!   unit of length of the PDK's `ledare.Simulation` (and, for a
//!   capacitor, its ordered flat plate nets `(top, bottom)`). Cards are matched
//!   to their schematic sub-pool, each sub-pool's card count is verified
//!   against the sum of its members' schematic multipliers, and each card takes
//!   an equal share (`amperes / count`) of its own sub-pool's simulated
//!   operating-point current(s).
//! - **Single schematic passive:** a singleton card or multiple unsized cards
//!   of one member need no dimensions and keep equal shares; if a single
//!   member's multiple extracted cards carry differing dimensions, attribution
//!   is refused loudly rather than guessed with a simplified model.
//! - **Unattributable or missing passives** (missing, partial, or non-positive
//!   sizes where parallel passives must be told apart; unknown PDK cell; mixed
//!   sized and unsized cards; unmatched size or capacitor plate order; a
//!   sub-pool whose extracted card count disagrees with its schematic
//!   multiplier sum; or a schematic parallel passive group with zero extracted
//!   cards) are refused loudly via `MirrorError` when drops solve a net they
//!   sit on.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use circuit::devices;
use circuit_rust_proto::ledare::{Device as ProtoDevice, Module, Package, device, module::Body};
use net_names::{self as names, Card as _, LEVELS};
use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::Simulation;

use crate::Raised;
use crate::cards::Card;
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

/// Geometry specification of a PDK resistor class.
#[derive(Clone, Debug)]
struct ResistorSpec {
    width_param: String,
    length_param: String,
    fixed_width_nm: i64,
}

/// Geometry specification of a PDK capacitor class.
#[derive(Clone, Debug)]
struct CapacitorSpec {
    width_param: String,
    length_param: String,
}

/// How extracted passive cards of a PDK carry device sizes, derived from its
/// descriptor and its `ledare.Simulation`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sizing {
    pub(crate) extracted_cells: HashMap<String, String>,
    length_unit_m: f64,
    resistors: HashMap<String, ResistorSpec>,
    capacitors: HashMap<String, CapacitorSpec>,
}

impl Sizing {
    /// Extracts passive SPICE card geometry rules and extracted-cell mappings
    /// from `pdk`, its sizes in the netlists' unit of length of `simulation`,
    /// the PDK's `ledare.Simulation` (decisions/pdks_and_tools.md,
    /// "`Simulation` is a file of its own, ...").
    pub(crate) fn of(pdk: &Pdk, simulation: &Simulation) -> Sizing {
        let extracted_cells = crate::report::extracted_cells(pdk);
        let resistors = pdk
            .resistor_classes
            .iter()
            .map(|r| {
                (
                    r.cell.clone(),
                    ResistorSpec {
                        width_param: r.spice.width.to_ascii_lowercase(),
                        length_param: r.spice.length.to_ascii_lowercase(),
                        fixed_width_nm: r.fixed_width_nm,
                    },
                )
            })
            .collect();
        let capacitors = pdk
            .capacitor_classes
            .iter()
            .map(|c| {
                (
                    c.cell.clone(),
                    CapacitorSpec {
                        width_param: c.spice.width.to_ascii_lowercase(),
                        length_param: c.spice.length.to_ascii_lowercase(),
                    },
                )
            })
            .collect();
        Sizing {
            extracted_cells,
            length_unit_m: simulation.length_unit_m,
            resistors,
            capacitors,
        }
    }

    /// Whether a real PDK length scale is configured (false for an empty test
    /// `Simulation::default()`).
    fn is_configured(&self) -> bool {
        self.length_unit_m > 0.0 && self.length_unit_m.is_finite()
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
        format!("{} by {} um", um(self.width_nm), um(self.length_nm))
    }
}

/// Formats whole nanometers in micrometers without trailing zeros (as `places.py`'s `_um`).
fn um(nm: i64) -> String {
    let whole = nm.unsigned_abs() / 1_000;
    let frac = nm.unsigned_abs() % 1_000;
    let sign = if nm < 0 { "-" } else { "" };
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let s = format!("{frac:03}");
        format!("{sign}{whole}.{}", s.trim_end_matches('0'))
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

/// Result of reading one extracted passive card's geometry from its SPICE parameters.
#[derive(Clone, Debug)]
enum CardSize {
    Known(DeviceSize),
    /// The card has no size parameters (e.g. a synthetic test netlist omitting geometry).
    Missing(Vec<String>),
    /// The PDK descriptor has no class spec for this cell (e.g. `Pdk::default()` or unknown cell).
    NoSpec,
    /// A size parameter is present but malformed, non-positive, or only partially specified.
    Malformed(String),
}

/// Parses a SPICE length parameter (in `length_unit_m` meters) to whole nm (rounded half to even).
fn parse_length_nm(raw: &str, length_unit_m: f64) -> Option<i64> {
    let read = names::number(raw, 0).ok()?;
    let scaled = read * length_unit_m * 1e9;
    if !scaled.is_finite() || scaled <= 0.0 {
        return None;
    }
    let rounded = scaled.round_ties_even();
    if rounded < 1.0 || rounded >= (i64::MAX as f64) {
        return None;
    }
    Some(rounded as i64)
}

/// Reads all `name=value` parameters from `card`, lowercasing ASCII names (last wins).
fn card_parameters<'a>(card: &'a Card<'a>) -> HashMap<String, &'a str> {
    let mut params = HashMap::new();
    for word in card.words() {
        if let Some((name, value)) = word.split_once('=') {
            params.insert(name.to_ascii_lowercase(), value);
        }
    }
    params
}

/// Reads an extracted passive card's size according to `sizing` and its schematic device `kind`.
fn read_card_size(
    card: &Card<'_>,
    schematic_cell: &str,
    kind: DeviceKind,
    sizing: &Sizing,
) -> CardSize {
    if !sizing.is_configured() {
        return CardSize::NoSpec;
    }
    let params = card_parameters(card);
    let unit_m = sizing.length_unit_m;
    match kind {
        DeviceKind::Resistor => {
            let Some(spec) = sizing.resistors.get(schematic_cell) else {
                return CardSize::NoSpec;
            };
            read_dims(
                &params,
                &spec.width_param,
                &spec.length_param,
                spec.fixed_width_nm,
                unit_m,
            )
        }
        DeviceKind::Capacitor => {
            let Some(spec) = sizing.capacitors.get(schematic_cell) else {
                return CardSize::NoSpec;
            };
            read_dims(&params, &spec.width_param, &spec.length_param, 0, unit_m)
        }
        DeviceKind::Mosfet | DeviceKind::Diode => CardSize::NoSpec,
    }
}

/// Reads width and length parameters (supporting a fixed resistor width when `width_param` is empty).
fn read_dims(
    params: &HashMap<String, &str>,
    width_param: &str,
    length_param: &str,
    fixed_width_nm: i64,
    unit_m: f64,
) -> CardSize {
    if length_param.is_empty() {
        return CardSize::Malformed(
            "device class declares no length parameter in the PDK descriptor".to_string(),
        );
    }
    if width_param.is_empty() && fixed_width_nm <= 0 {
        return CardSize::Malformed(
            "device class declares neither width parameter nor fixed width in the PDK descriptor"
                .to_string(),
        );
    }
    let raw_l = params.get(length_param).copied();
    if width_param.is_empty() {
        return match raw_l {
            None => CardSize::Missing(vec![length_param.to_string()]),
            Some(l) => match parse_length_nm(l, unit_m) {
                Some(length_nm) => CardSize::Known(DeviceSize {
                    width_nm: fixed_width_nm,
                    length_nm,
                }),
                None => CardSize::Malformed(format!("has unreadable {length_param}={l}")),
            },
        };
    }
    let raw_w = params.get(width_param).copied();
    match (raw_w, raw_l) {
        (None, None) => CardSize::Missing(vec![width_param.to_string(), length_param.to_string()]),
        (Some(_), None) => CardSize::Malformed(format!("has no {length_param}")),
        (None, Some(_)) => CardSize::Malformed(format!("has no {width_param}")),
        (Some(w), Some(l)) => {
            let Some(width_nm) = parse_length_nm(w, unit_m) else {
                return CardSize::Malformed(format!("has unreadable {width_param}={w}"));
            };
            let Some(length_nm) = parse_length_nm(l, unit_m) else {
                return CardSize::Malformed(format!("has unreadable {length_param}={l}"));
            };
            CardSize::Known(DeviceSize {
                width_nm,
                length_nm,
            })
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
    cards: &[ExtractedCard<'_>],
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
    cards: &[ExtractedCard<'_>],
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
    let mut parsed_sizes: Vec<CardSize> = Vec::with_capacity(indices.len());
    for &idx in indices {
        let size = read_card_size(cards[idx].card, schematic_cell, kind, sizing);
        if let CardSize::Malformed(why) = &size {
            return Err(format!(
                "cannot attribute {group_name}: extracted card {} ({schematic_cell}) {why}",
                cards[idx].extracted.name
            ));
        }
        parsed_sizes.push(size);
    }

    let known_count = parsed_sizes
        .iter()
        .filter(|s| matches!(s, CardSize::Known(_)))
        .count();
    if known_count > 0 && known_count < parsed_sizes.len() {
        let missing = indices
            .iter()
            .zip(&parsed_sizes)
            .find_map(|(&idx, s)| match s {
                CardSize::Missing(fields) => Some(format!(
                    "{} has no {}",
                    cards[idx].extracted.name,
                    fields.join(" or ")
                )),
                CardSize::NoSpec => Some(format!(
                    "{} ({schematic_cell}) has no geometry spec",
                    cards[idx].extracted.name
                )),
                CardSize::Known(_) | CardSize::Malformed(_) => None,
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
            let distinct: BTreeSet<DeviceSize> = parsed_sizes
                .iter()
                .map(|s| match *s {
                    CardSize::Known(sz) => sz,
                    _ => unreachable!("all cards have known sizes"),
                })
                .collect();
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
    let mut distinct_sizes: HashSet<Option<DeviceSize>> = HashSet::new();
    for m in members {
        let info = &schematic[m];
        distinct_sizes.insert(info.size);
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
    let sizes_differ = distinct_sizes.len() > 1;

    // Cards without readable sizes.
    if known_count == 0 {
        if sizes_differ || sizing.is_configured() {
            let detail = match &parsed_sizes[0] {
                CardSize::Missing(fields) => format!(
                    "extracted card {} ({schematic_cell}) has no {}",
                    cards[indices[0]].extracted.name,
                    fields.join(" or ")
                ),
                CardSize::NoSpec => format!(
                    "cell {schematic_cell} of extracted card {} has no geometry specification in the PDK",
                    cards[indices[0]].extracted.name
                ),
                CardSize::Known(_) | CardSize::Malformed(_) => unreachable!(),
            };
            return Err(format!("cannot attribute {group_name}: {detail}"));
        }
        // Unconfigured PDK (synthetic unit tests with `Pdk::default()` and uniform/unset sizes).
        let all: HashSet<String> = members.iter().cloned().collect();
        return Ok(vec![
            CardAllocation {
                members: all,
                copies: indices.len(),
            };
            indices.len()
        ]);
    }

    if let Some(missing) = members.iter().find(|m| schematic[*m].size.is_none()) {
        return Err(format!(
            "cannot attribute {group_name}: schematic device {missing} has no dimensions"
        ));
    }

    let sizes: Vec<DeviceSize> = parsed_sizes
        .into_iter()
        .map(|s| match s {
            CardSize::Known(sz) => sz,
            _ => unreachable!("all cards have known sizes"),
        })
        .collect();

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
    cards: &[ExtractedCard<'_>],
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

fn card_cap_ends(card: &ExtractedCard<'_>, group_name: &str) -> Result<(String, String), String> {
    match card.extracted.nets.as_slice() {
        [a, b] => Ok((a.clone(), b.clone())),
        other => Err(format!(
            "cannot attribute {group_name}: extracted capacitor card {} has {} terminals, expected 2",
            card.extracted.name,
            other.len()
        )),
    }
}
