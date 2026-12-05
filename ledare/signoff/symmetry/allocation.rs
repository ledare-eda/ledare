// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Per-card current attribution for the symmetry check's wiring drops:
//! each extracted card takes the current of the schematic device(s) that match
//! its geometry (and, for a capacitor, its plate order), and when several
//! cards of different sizes belong to one member, splits that member's current
//! in proportion to each card's physical weight — conductance (`W/L`) for
//! resistors and MOSFETs, plate area (`W*L`, matching both capacitance and
//! GF180MCU's MIM `r_leak`) for capacitors, and junction area for diodes.
//! Cards of one size keep equal shares (`amperes / count`), preserving exact
//! floating-point parity with prior reports. Unattributable cards (missing or
//! invalid size, unknown cell, mismatched size or plate order, or a missing
//! parallel member) are refused loudly via `MirrorError` rather than guessed.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use circuit::devices;
use circuit_rust_proto::ledare::{Device as ProtoDevice, Module, Package, device, module::Body};
use net_names::{self as names, Card as _, LEVELS};
use pdk_rust_proto::ledare::Pdk;

use crate::Raised;
use crate::cards::Card;
use crate::compare::ExtractedCard;

/// The physical kind of a layout device for current allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeviceKind {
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

/// Geometry specification of a PDK diode class.
#[derive(Clone, Debug)]
struct DiodeSpec {
    area_param: String,
    perimeter_param: String,
}

/// How extracted cards of a PDK carry device sizes, derived from `Pdk`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sizing {
    pub(crate) extracted_cells: HashMap<String, String>,
    length_unit_m: f64,
    resistors: HashMap<String, ResistorSpec>,
    capacitors: HashMap<String, CapacitorSpec>,
    mosfets: HashSet<String>,
    diodes: HashMap<String, DiodeSpec>,
}

impl Sizing {
    /// Extracts SPICE card geometry rules and extracted-cell mappings from `pdk`.
    pub(crate) fn of(pdk: &Pdk) -> Sizing {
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
        let mosfets = pdk
            .device_classes
            .iter()
            .flat_map(|dc| [dc.nmos.cell.clone(), dc.pmos.cell.clone()])
            .filter(|cell| !cell.is_empty())
            .collect();
        let diodes = pdk
            .diode_classes
            .iter()
            .map(|d| {
                (
                    d.cell.clone(),
                    DiodeSpec {
                        area_param: d.spice.area.to_ascii_lowercase(),
                        perimeter_param: d.spice.perimeter.to_ascii_lowercase(),
                    },
                )
            })
            .collect();
        Sizing {
            extracted_cells,
            length_unit_m: pdk.simulation.length_unit_m,
            resistors,
            capacitors,
            mosfets,
            diodes,
        }
    }

    /// Whether a real PDK length scale is configured (false for empty test `Pdk::default()`).
    fn is_configured(&self) -> bool {
        self.length_unit_m > 0.0 && self.length_unit_m.is_finite()
    }
}

/// Whole-nanometer device size used to match extracted cards to schematic devices
/// and to weight currents across cards of different sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum DeviceSize {
    Dims {
        width_nm: i64,
        length_nm: i64,
    },
    Diode {
        area_nm2: i64,
        perimeter_nm: Option<i64>,
    },
}

impl DeviceSize {
    /// Physical current-sharing weight of a device of this size.
    ///
    /// - Resistors and MOSFETs in parallel share current in proportion to conductance (`W / L`).
    /// - Capacitors in parallel share capacitive current and GF180MCU MIM DC leakage
    ///   (`r_leak = 1 / (gleak * c_width * c_length)`) in proportion to plate area (`W * L`).
    /// - Diodes in parallel share junction current in proportion to junction area.
    fn weight(self, kind: DeviceKind) -> f64 {
        match (self, kind) {
            (
                DeviceSize::Dims {
                    width_nm,
                    length_nm,
                },
                DeviceKind::Resistor | DeviceKind::Mosfet,
            ) => (width_nm as f64) / (length_nm as f64),
            (
                DeviceSize::Dims {
                    width_nm,
                    length_nm,
                },
                DeviceKind::Capacitor,
            ) => (width_nm as f64) * (length_nm as f64),
            (DeviceSize::Diode { area_nm2, .. }, DeviceKind::Diode) => area_nm2 as f64,
            // Unreachable for matched kind/size pairs; handled explicitly.
            (
                DeviceSize::Dims {
                    width_nm,
                    length_nm,
                },
                DeviceKind::Diode,
            ) => (width_nm as f64) * (length_nm as f64),
            (
                DeviceSize::Diode { area_nm2, .. },
                DeviceKind::Mosfet | DeviceKind::Resistor | DeviceKind::Capacitor,
            ) => area_nm2 as f64,
        }
    }

    fn describe(self) -> String {
        match self {
            DeviceSize::Dims {
                width_nm,
                length_nm,
            } => format!("{} by {} um", um(width_nm), um(length_nm)),
            DeviceSize::Diode {
                area_nm2,
                perimeter_nm: Some(perim),
            } => format!("area {} um^2, perimeter {} um", um2(area_nm2), um(perim)),
            DeviceSize::Diode {
                area_nm2,
                perimeter_nm: None,
            } => format!("area {} um^2", um2(area_nm2)),
        }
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

/// Formats whole square nanometers in square micrometers without trailing zeros.
fn um2(nm2: i64) -> String {
    let whole = nm2.unsigned_abs() / 1_000_000;
    let frac = nm2.unsigned_abs() % 1_000_000;
    let sign = if nm2 < 0 { "-" } else { "" };
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let s = format!("{frac:06}");
        format!("{sign}{whole}.{}", s.trim_end_matches('0'))
    }
}

/// How an extracted card shares the current of its attributed schematic device(s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Share {
    /// Equal split among `count` cards of one size (`amperes / count as f64`).
    Equal(usize),
    /// Physical weight-proportional split across cards of different sizes
    /// (`amperes * (weight / total)`).
    Weighted { weight: f64, total: f64 },
}

impl Share {
    pub(crate) fn of(self, amperes: f64) -> f64 {
        match self {
            Share::Equal(count) => amperes / count as f64,
            Share::Weighted { weight, total } => amperes * (weight / total),
        }
    }
}

/// Attribution result for one extracted card: which schematic device flat names
/// supply its current and what fraction of their sum it carries.
#[derive(Clone, Debug)]
pub(crate) struct CardAllocation {
    pub(crate) members: HashSet<String>,
    pub(crate) share: Share,
}

/// Schematic device geometry and ordered capacitor plate nets in the flat netlist.
#[derive(Clone, Debug)]
struct SchematicInfo {
    kind: DeviceKind,
    size: Option<DeviceSize>,
    /// For a capacitor, its flat `(top, bottom)` plate nets in order.
    cap_ends: Option<(String, String)>,
}

/// Key identifying a distinguishable schematic sub-pool inside a `net_names::matched` group.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SubPoolKey {
    Capacitor {
        ends: (String, String),
        size: Option<DeviceSize>,
    },
    Other(Option<DeviceSize>),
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
            SubPoolKey::Other(Some(sz)) => sz.describe(),
            SubPoolKey::Other(None) => "no size".to_string(),
        }
    }
}

/// Result of reading one extracted card's geometry from its SPICE parameters.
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

/// Parses a SPICE area parameter (in `length_unit_m^2` m²) to whole nm² (rounded half to even).
fn parse_area_nm2(raw: &str, length_unit_m: f64) -> Option<i64> {
    let read = names::number(raw, 0).ok()?;
    let scaled = read * length_unit_m * length_unit_m * 1e18;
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

/// Reads an extracted card's size according to `sizing` and its schematic device `kind`.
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
        DeviceKind::Mosfet => {
            if !sizing.mosfets.contains(schematic_cell) {
                return CardSize::NoSpec;
            }
            read_dims(&params, "w", "l", 0, unit_m)
        }
        DeviceKind::Diode => {
            let Some(spec) = sizing.diodes.get(schematic_cell) else {
                return CardSize::NoSpec;
            };
            if spec.area_param.is_empty() {
                return CardSize::Malformed(
                    "diode class declares no area parameter in the PDK descriptor".to_string(),
                );
            }
            let raw_area = params.get(&spec.area_param).copied();
            if spec.perimeter_param.is_empty() {
                return match raw_area {
                    None => CardSize::Missing(vec![spec.area_param.clone()]),
                    Some(a) => match parse_area_nm2(a, unit_m) {
                        Some(area_nm2) => CardSize::Known(DeviceSize::Diode {
                            area_nm2,
                            perimeter_nm: None,
                        }),
                        None => {
                            CardSize::Malformed(format!("has unreadable {}={a}", spec.area_param))
                        }
                    },
                };
            }
            let raw_perim = params.get(&spec.perimeter_param).copied();
            match (raw_area, raw_perim) {
                (None, None) => {
                    CardSize::Missing(vec![spec.area_param.clone(), spec.perimeter_param.clone()])
                }
                (Some(a), Some(p)) => {
                    let Some(area_nm2) = parse_area_nm2(a, unit_m) else {
                        return CardSize::Malformed(format!(
                            "has unreadable {}={a}",
                            spec.area_param
                        ));
                    };
                    let Some(perim_nm) = parse_length_nm(p, unit_m) else {
                        return CardSize::Malformed(format!(
                            "has unreadable {}={p}",
                            spec.perimeter_param
                        ));
                    };
                    CardSize::Known(DeviceSize::Diode {
                        area_nm2,
                        perimeter_nm: Some(perim_nm),
                    })
                }
                (Some(_), None) => CardSize::Malformed(format!("has no {}", spec.perimeter_param)),
                (None, Some(_)) => CardSize::Malformed(format!("has no {}", spec.area_param)),
            }
        }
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
                Some(length_nm) => CardSize::Known(DeviceSize::Dims {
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
            CardSize::Known(DeviceSize::Dims {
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

/// Extracts schematic kind, whole-nm size, and (for capacitors) ordered flat plate nets
/// for every device in `package`'s hierarchy, keyed by its flat netlist name.
fn schematic_info(
    package: &Package,
    sizing: &Sizing,
) -> Result<HashMap<String, SchematicInfo>, Raised> {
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
                if let Some(info) = device_info(device, &frame, &prefix, sizing)? {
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
    sizing: &Sizing,
) -> Result<Option<SchematicInfo>, Raised> {
    let Some(kind) = &device.kind else {
        return Ok(None);
    };
    match kind {
        device::Kind::Mosfet(m) => {
            let size = (m.finger_width_nm > 0 && m.length_nm > 0).then_some(DeviceSize::Dims {
                width_nm: m.finger_width_nm,
                length_nm: m.length_nm,
            });
            Ok(Some(SchematicInfo {
                kind: DeviceKind::Mosfet,
                size,
                cap_ends: None,
            }))
        }
        device::Kind::PdkResistor(r) => {
            let size = (r.width_nm > 0 && r.length_nm > 0).then_some(DeviceSize::Dims {
                width_nm: r.width_nm,
                length_nm: r.length_nm,
            });
            Ok(Some(SchematicInfo {
                kind: DeviceKind::Resistor,
                size,
                cap_ends: None,
            }))
        }
        device::Kind::PdkCapacitor(c) => {
            let size = (c.width_nm > 0 && c.length_nm > 0).then_some(DeviceSize::Dims {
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
                cap_ends,
            }))
        }
        device::Kind::PdkDiode(d) => {
            let has_perim = sizing
                .diodes
                .get(&d.cell)
                .is_some_and(|spec| !spec.perimeter_param.is_empty());
            let size = if d.width_nm > 0 && d.length_nm > 0 {
                let area_nm2 = d.width_nm.checked_mul(d.length_nm);
                let perimeter_nm = if has_perim {
                    d.width_nm
                        .checked_add(d.length_nm)
                        .and_then(|s| s.checked_mul(2))
                } else {
                    None
                };
                area_nm2.map(|area_nm2| DeviceSize::Diode {
                    area_nm2,
                    perimeter_nm,
                })
            } else {
                None
            };
            Ok(Some(SchematicInfo {
                kind: DeviceKind::Diode,
                size,
                cap_ends: None,
            }))
        }
        device::Kind::IdealResistor(_)
        | device::Kind::IdealCapacitor(_)
        | device::Kind::IdealInductor(_)
        | device::Kind::VoltageSource(_)
        | device::Kind::CurrentSource(_)
        | device::Kind::Vcvs(_)
        | device::Kind::Vccs(_) => Ok(None),
    }
}

/// Computes the per-card current allocation (or a deferred refusal reason) for every
/// extracted card matched in `cards`.
pub(crate) fn allocate_cards(
    cards: &[ExtractedCard<'_>],
    package: &Package,
    sizing: &Sizing,
) -> Result<Vec<Result<CardAllocation, Rc<str>>>, Raised> {
    let schematic = schematic_info(package, sizing)?;
    let mut by_group: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut group_at: HashMap<&str, usize> = HashMap::new();
    for (idx, card) in cards.iter().enumerate() {
        let slot = *group_at.entry(card.name.as_str()).or_insert_with(|| {
            by_group.push((card.name.as_str(), Vec::new()));
            by_group.len() - 1
        });
        by_group[slot].1.push(idx);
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
    Ok(out
        .into_iter()
        .map(|slot| slot.expect("every card belongs to one group"))
        .collect())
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

    // Single schematic device (not parallel with another schematic device).
    if members.len() == 1 {
        let single: HashSet<String> = [members[0].clone()].into();
        if indices.len() == 1 || known_count == 0 {
            return Ok(vec![
                CardAllocation {
                    members: single,
                    share: Share::Equal(indices.len()),
                };
                indices.len()
            ]);
        }
        let sizes: Vec<DeviceSize> = parsed_sizes
            .into_iter()
            .map(|s| match s {
                CardSize::Known(sz) => sz,
                _ => unreachable!("all cards have known sizes"),
            })
            .collect();
        return Ok(weighted_or_equal(&single, &sizes, kind));
    }

    // Parallel schematic devices (A+B): partition schematic members into distinguishable sub-pools.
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
            DeviceKind::Mosfet | DeviceKind::Resistor | DeviceKind::Diode => {
                SubPoolKey::Other(info.size)
            }
        };
        subpools.entry(key).or_default().push(m.clone());
    }
    let sizes_differ = distinct_sizes.len() > 1;
    let has_schematic_size = distinct_sizes.iter().any(Option::is_some);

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
                share: Share::Equal(indices.len()),
            };
            indices.len()
        ]);
    }

    let sizes: Vec<DeviceSize> = parsed_sizes
        .into_iter()
        .map(|s| match s {
            CardSize::Known(sz) => sz,
            _ => unreachable!("all cards have known sizes"),
        })
        .collect();

    if has_schematic_size {
        return assign_subpools(group_name, indices, cards, &subpools, kind, Some(&sizes));
    }

    // Schematic sizes were unset (synthetic tests), but cards carry sizes:
    // partition by capacitor plate order if applicable, and weight within each bucket by card size.
    if kind == DeviceKind::Capacitor {
        let mut by_ends: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        for (pos, &idx) in indices.iter().enumerate() {
            let ends = card_cap_ends(&cards[idx], group_name)?;
            by_ends.entry(ends).or_default().push(pos);
        }
        let mut allocations: Vec<Option<CardAllocation>> = vec![None; indices.len()];
        for (key, pool_members) in &subpools {
            let SubPoolKey::Capacitor { ends, .. } = key else {
                unreachable!()
            };
            let Some(positions) = by_ends.remove(ends) else {
                return Err(format!(
                    "cannot attribute {group_name}: {} ({}) has no extracted card",
                    pool_members.join(", "),
                    key.describe()
                ));
            };
            let set: HashSet<String> = pool_members.iter().cloned().collect();
            let bucket_sizes: Vec<DeviceSize> = positions.iter().map(|&p| sizes[p]).collect();
            for (pos, alloc) in
                positions
                    .into_iter()
                    .zip(weighted_or_equal(&set, &bucket_sizes, kind))
            {
                allocations[pos] = Some(alloc);
            }
        }
        if let Some((ends, positions)) = by_ends.into_iter().next() {
            return Err(format!(
                "cannot attribute {group_name}: extracted card {} has plates ({}, {}), which matches no schematic member",
                cards[indices[positions[0]]].extracted.name, ends.0, ends.1
            ));
        }
        return Ok(allocations.into_iter().map(Option::unwrap).collect());
    }

    let all: HashSet<String> = members.iter().cloned().collect();
    Ok(weighted_or_equal(&all, &sizes, kind))
}

/// Assigns each card in `indices` to its exact schematic sub-pool in `subpools`,
/// refusing any card that matches no sub-pool and any sub-pool with zero cards.
fn assign_subpools(
    group_name: &str,
    indices: &[usize],
    cards: &[ExtractedCard<'_>],
    subpools: &BTreeMap<SubPoolKey, Vec<String>>,
    kind: DeviceKind,
    sizes: Option<&[DeviceSize]>,
) -> Result<Vec<CardAllocation>, String> {
    let mut bucket: BTreeMap<SubPoolKey, Vec<usize>> = BTreeMap::new();
    for (pos, &idx) in indices.iter().enumerate() {
        let size = sizes.map(|s| s[pos]);
        let key = match kind {
            DeviceKind::Capacitor => SubPoolKey::Capacitor {
                ends: card_cap_ends(&cards[idx], group_name)?,
                size,
            },
            DeviceKind::Mosfet | DeviceKind::Resistor | DeviceKind::Diode => {
                SubPoolKey::Other(size)
            }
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
        let Some(positions) = bucket.get(key) else {
            return Err(format!(
                "cannot attribute {group_name}: {} ({}) has no extracted card",
                pool_members.join(", "),
                key.describe()
            ));
        };
        let set: HashSet<String> = pool_members.iter().cloned().collect();
        let share = Share::Equal(positions.len());
        for &pos in positions {
            allocations[pos] = Some(CardAllocation {
                members: set.clone(),
                share,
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

/// Equal share when all cards share one size (0-ULP identical to `amperes / count`);
/// otherwise physical weight-proportional share (`W/L`, `W*L`, or `area`).
fn weighted_or_equal(
    members: &HashSet<String>,
    sizes: &[DeviceSize],
    kind: DeviceKind,
) -> Vec<CardAllocation> {
    if sizes.iter().all(|&s| s == sizes[0]) {
        return vec![
            CardAllocation {
                members: members.clone(),
                share: Share::Equal(sizes.len()),
            };
            sizes.len()
        ];
    }
    let weights: Vec<f64> = sizes.iter().map(|&s| s.weight(kind)).collect();
    let total = cpython_math::builtin_sum(weights.iter().copied()).unwrap_or(0.0);
    weights
        .into_iter()
        .map(|weight| CardAllocation {
            members: members.clone(),
            share: Share::Weighted { weight, total },
        })
        .collect()
}
