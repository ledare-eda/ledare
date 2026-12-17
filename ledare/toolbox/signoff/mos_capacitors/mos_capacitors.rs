// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The MOS capacitors' check of a block's circuit: the gate area of its MOSFETs
//! wired as capacitors, together, against a figure, in the sign-off report's
//! findings (docs/proposals/done/pdk_rules.md, G19). The sign-off program runs
//! it on a block's circuit and its cells' dummies; its tests of circuits read
//! this package's fixtures (mos_capacitors_fixtures_test.rs;
//! proposals/done/layout_in_rust.md, step 15j).
//!
//! GF180MCU §5.3 item 5 recommends restricting the oxide area used for
//! decoupling. A random defect can fail the oxide anywhere on that area,
//! so the check holds the total: devices in parallel, fingers or a
//! multiplier add up, as one large
//! device's area would. A MOSFET is wired as a capacitor where its drain and
//! source are on one net and its gate on another, whatever its body's net:
//! under the well bias's rules a body is on a rail, so a capacitor between two
//! other nets leaves its body there, and its oxide costs the same. A device
//! whose gate is on its drain and source's net too holds no voltage across its
//! oxide, and is no capacitor. Every device class counts, thick oxide too: the
//! guideline names thin gate oxide, but no source read gives a thick gate a
//! lower defect density, so the check holds both alike.
//!
//! It reads the circuit, flat, as the well bias's check does (the crate
//! `well_bias`): the block's own module and the modules that it places, at
//! every level, each net as the block's module connects it; and, where it is
//! given them, the dummies that each module's cell draws and its netlist
//! doesn't have (`Geometry.dummies` in ledare/layout/cell.proto), each on its
//! module's nets, its source and drain on one and its gate on its bulk, so a
//! dummy on a net other than its bulk is a capacitor in the silicon. A module
//! of SPICE text, whose devices it can't see, is its error. Its one item is the
//! block's MOS capacitors (`ITEM`), its value their gate area in um^2, each
//! device's finger width times its length, fingers and multiplier, summed,
//! against the figure, which it must not exceed; its `context` names how many
//! there are and the largest, "3 MOSFETs wired as capacitors, the largest
//! X1/M2, 36 um^2", and its `devices` each of them that the circuit has, in
//! the order of their names, so that the sign-off view can show them: not a
//! dummy that a cell draws, which no view of the circuit's devices names. A
//! circuit without one has no finding. The answer says
//! whether it runs: by its figure (`limits`); one that is unchecked the report
//! lists without a finding.
//!
//! A MOSFET is wired as a capacitor where its drain and source are on one net
//! and its gate on another, each net as the block's own module connects it, of
//! the block's module and the modules that it places, at every level, and of
//! the dummies that each module's cell draws (`Geometry.dummies` in
//! ledare/layout/cell.proto). Each net is its placement's
//! (`signoff_items::Placements`) and its name there, so that the walk, with a
//! stack of its own, copies no path; a capacitor's item is made of its
//! placement's path alone.

use std::cmp::Ordering;
use std::collections::HashMap;

use circuit::modules::Modules;
use circuit_rust_proto::ledare::{Device, Module, Mosfet, Package, device, module};
use num_bigint::BigInt;
use report_rust_proto::ledare::{FindingPart, MosCapacitorPart, SignoffFinding, finding_part};
use signoff_items::{ROOT, Walk};
use signoff_rust_proto::ledare::__buffa::oneof::mos_capacitor_area::Answer;
use signoff_rust_proto::ledare::MosCapacitorArea;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "mos_capacitor_area";

/// The one item, as a block lists it.
pub const ITEM: &str = signoff_checks::item_keys::MOS_CAPACITORS_ITEM;

/// The dummies that each module's cell draws, by the module's name
/// (`Geometry.dummies`).
pub type Dummies = HashMap<String, Vec<Device>>;

/// Why the check can't measure a circuit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A module of cards, whose devices the check can't see: the
    /// check's own error (`MosCapacitorError`), in its words.
    Spice(String),
    /// A module that the package doesn't have, by its name, where the
    /// Python's `modules[name]` raised a `KeyError`.
    Missing(String),
    /// The figure isn't a quantity of an area, where quantity.py's
    /// `value_in` raised a `QuantityError`, in its words.
    Quantity(String),
    /// A figure of 0, where the Python's ratio raised a
    /// `ZeroDivisionError`.
    ZeroDivision,
    /// A module placed within itself, where the Python's recursion raised
    /// a `RecursionError`.
    Recursion,
}

/// A MOSFET wired as a capacitor: the device, as an item names it
/// (`signoff_items::device`), its gate area in um^2, and whether it is a
/// dummy that its module's cell draws, which the circuit doesn't have.
#[derive(Clone, Debug, PartialEq)]
pub struct Capacitor {
    pub device: String,
    pub area_um2: f64,
    pub dummy: bool,
}

struct MeasuredCapacitor {
    capacitor: Capacitor,
    level1: Option<String>,
    local_device: String,
    exact_area_nm2: BigInt,
}

/// The MOS capacitors' finding of the circuit `package`, its top module
/// the block's, with its cells' `dummies`: their gate area together against
/// the figure, whether or not it exceeds it; none where the circuit has
/// none, or the PDK doesn't answer the hazard by its figure.
pub fn findings(
    package: &Package,
    hazard: &MosCapacitorArea,
    dummies: &Dummies,
) -> Result<Vec<SignoffFinding>, Error> {
    let Some(Answer::Limits(limits)) = &hazard.answer else {
        return Ok(Vec::new());
    };
    let found = measured_capacitors(package, dummies)?;
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let areas: Vec<f64> = found.iter().map(|c| c.capacitor.area_um2).collect();
    let total = builtin_sum(&areas);
    let figure =
        quantity::value_in(&limits.at_most, "um^2").map_err(|e| Error::Quantity(e.to_string()))?;
    // The largest, and of those as large, the first by name: the first of
    // the least by (-area, name), as Python's `min` keeps it.
    let mut largest = &found[0].capacitor;
    for entry in &found[1..] {
        let capacitor = &entry.capacitor;
        let order = (-capacitor.area_um2)
            .partial_cmp(&-largest.area_um2)
            .unwrap_or(Ordering::Equal)
            .then_with(|| capacitor.device.cmp(&largest.device));
        if order == Ordering::Less {
            largest = capacitor;
        }
    }
    let count = if found.len() == 1 {
        "1 MOSFET wired as a capacitor,".to_owned()
    } else {
        format!("{} MOSFETs wired as capacitors, the largest", found.len())
    };
    if figure == 0.0 {
        return Err(Error::ZeroDivision);
    }
    let holder: Option<&str> = match found[0].level1.as_deref() {
        Some(inst) if found.iter().all(|c| c.level1.as_deref() == Some(inst)) => Some(inst),
        _ => None,
    };
    let mut part_devices: Vec<String> = Vec::new();
    let mut part_dummies: Vec<String> = Vec::new();
    let mut total_area_nm2 = BigInt::from(0);
    for entry in &found {
        total_area_nm2 += &entry.exact_area_nm2;
        let name = if holder.is_some() {
            entry.local_device.clone()
        } else {
            entry.capacitor.device.clone()
        };
        if entry.capacitor.dummy {
            part_dummies.push(name);
        } else {
            part_devices.push(name);
        }
    }
    part_devices.sort();
    part_dummies.sort();
    Ok(vec![SignoffFinding {
        hazard: HAZARD.to_owned(),
        item: ITEM.to_owned(),
        value: total,
        limit: figure,
        ratio: total / figure,
        unit: "um^2".to_owned(),
        source: hazard.source.clone(),
        guideline: hazard.guideline,
        context: format!(
            "{count} {}, {} um^2",
            largest.device,
            area(largest.area_um2)
        ),
        devices: found
            .iter()
            .filter(|c| !c.capacitor.dummy)
            .map(|c| c.capacitor.device.clone())
            .collect(),
        parts: vec![FindingPart {
            instance: holder.unwrap_or("").to_owned(),
            local_item: ITEM.to_owned(),
            detail: Some(finding_part::Detail::MosCapacitor(Box::new(
                MosCapacitorPart {
                    devices: part_devices,
                    dummies: part_dummies,
                    total_area_nm2: total_area_nm2.to_string(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    }])
}

/// An area in um^2 as a finding's context says it: whole above 1000, so
/// that no area prints in an exponent's form, else to four figures, as
/// Python's ".0f" and ".4g" write them.
pub fn area(um2: f64) -> String {
    if um2 >= 1000.0 {
        python_format::format_fixed(um2, 0)
    } else {
        python_format::format_general(um2, 4)
    }
}

/// How many MOSFETs of the circuit `package`, with its cells' `dummies`,
/// the check holds: each wired as a capacitor, at every level
/// (`capacitors`).
pub fn held(package: &Package, dummies: &Dummies) -> Result<usize, Error> {
    Ok(capacitors(package, dummies)?.len())
}

/// A net as the block's own module connects it: the placement of the
/// module whose net it is, the block's own or a placed module's that no
/// port joins to one of the module that places it, and its name there.
type Net<'a> = (usize, &'a str);

/// Each MOSFET of the circuit `package` wired as a capacitor, its drain and
/// source on one net and its gate on another, of its top module and of the
/// modules that it places, at every level, and of the `dummies` of each
/// module's cell, by its item, with its gate area, in the order of their
/// items, as mos_capacitors.py sorted them. Its errors come in the order of
/// mos_capacitors.py's walk: a module, its devices, then its instances',
/// each instance's module looked up where the walk reaches it.
pub fn capacitors<'p>(package: &'p Package, dummies: &'p Dummies) -> Result<Vec<Capacitor>, Error> {
    Ok(measured_capacitors(package, dummies)?
        .into_iter()
        .map(|entry| entry.capacitor)
        .collect())
}

fn measured_capacitors<'p>(
    package: &'p Package,
    dummies: &'p Dummies,
) -> Result<Vec<MeasuredCapacitor>, Error> {
    let modules = Modules::of(package);
    let module_named = |name: &str| {
        modules
            .get(name)
            .ok_or_else(|| Error::Missing(name.to_owned()))
    };
    let top = module_named(&package.top)?;
    let mut found = Vec::new();
    // Each module to walk, by its name but the top's, its placement, and
    // the nets of the module that places it on which its ports are.
    type Visit<'p> = (Option<&'p str>, usize, HashMap<&'p str, Net<'p>>);
    let mut walk: Walk<'p, &'p str, Visit<'p>> = Walk::new((None, ROOT, HashMap::new()));
    while let Some((name, at, outer)) = walk.visit() {
        let module: &Module = match name {
            None => top,
            Some(name) => module_named(name)?,
        };
        walk.enter(module.name.as_str(), at)
            .map_err(|_| Error::Recursion)?;
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            let path = walk.path(at);
            let what = if path.is_empty() {
                "the block is".to_owned()
            } else {
                format!("{}, a module of", path.join("/"))
            };
            // A module of cards, in the words of the SPICE text that its body was
            // until step 6 of proposals/done/pdk_packages.md, which the reports keep.
            return Err(Error::Spice(format!(
                "{what} SPICE text ({}), whose devices the check can't see",
                module.name
            )));
        };
        let net = |name: &'p str| -> Net<'p> { outer.get(name).copied().unwrap_or((at, name)) };
        let drawn = dummies.get(&module.name).map_or(&[][..], Vec::as_slice);
        let mut path = None;
        let own = netlist.devices.len();
        for (k, device) in netlist.devices.iter().chain(drawn).enumerate() {
            let Some(device::Kind::Mosfet(m)) = &device.kind else {
                continue;
            };
            let (d, s, g) = (net(&m.d), net(&m.s), net(&m.g));
            if d == s && s != g {
                let path = path.get_or_insert_with(|| walk.path(at));
                let full_device = signoff_items::device(path, &device.name);
                let (level1, local_device) = match path.first() {
                    Some(&inst) if !inst.is_empty() => (
                        Some(inst.to_owned()),
                        signoff_items::device(&path[1..], &device.name),
                    ),
                    _ => (None, full_device.clone()),
                };
                found.push(MeasuredCapacitor {
                    capacitor: Capacitor {
                        device: full_device,
                        area_um2: area_nm2(m) / 1e6,
                        dummy: k >= own,
                    },
                    level1,
                    local_device,
                    exact_area_nm2: exact_area_nm2(m),
                });
            }
        }
        for instance in netlist.instances.iter().rev() {
            let inner = walk.place(at, instance.name.as_str());
            let joined: HashMap<&'p str, Net<'p>> = instance
                .connections
                .iter()
                .map(|c| (c.port.as_str(), net(&c.net)))
                .collect();
            walk.push((Some(instance.module.as_str()), inner, joined));
        }
    }
    #[cfg(test)]
    PEAK.with(|p| p.set(walk.placements.peak()));
    found.sort_by(|a, b| a.capacitor.device.cmp(&b.capacitor.device));
    Ok(found)
}

fn exact_area_nm2(m: &Mosfet) -> BigInt {
    BigInt::from(m.finger_width_nm)
        * BigInt::from(m.length_nm)
        * BigInt::from(m.fingers.max(1))
        * BigInt::from(m.multiplier.max(1))
}

/// A MOSFET's gate area in nm^2, its finger width times its length, times
/// its fingers and its multiplier, each at least 1, as Python's ints
/// multiply them, exactly, then made a float as Python's `int / float`
/// makes it: the nearest, ties to the even. The product of two 64-bit
/// sizes and two 32-bit counts is past 128 bits, so it is held in 192.
fn area_nm2(m: &Mosfet) -> f64 {
    let negative = (m.finger_width_nm < 0) != (m.length_nm < 0);
    let sizes =
        u128::from(m.finger_width_nm.unsigned_abs()) * u128::from(m.length_nm.unsigned_abs());
    let counts = u128::from(m.fingers.max(1).unsigned_abs())
        * u128::from(m.multiplier.max(1).unsigned_abs());
    // sizes * counts = high * 2^64 + low, high below 2^126.
    const LOW: u128 = u64::MAX as u128;
    let product_low = (sizes & LOW) * counts;
    let high = (sizes >> 64) * counts + (product_low >> 64);
    let low = product_low & LOW;
    let magnitude = if high == 0 {
        low as f64
    } else {
        // The top 64 bits, and whether any below them are set, rounded to
        // 53 by hand.
        let bits = 64 + (128 - high.leading_zeros());
        let shift = bits - 64;
        let (top, sticky) = if shift >= 64 {
            let inner = shift - 64;
            let dropped = high & ((1u128 << inner) - 1);
            ((high >> inner) as u64, dropped != 0 || low != 0)
        } else {
            let top = (high << (64 - shift)) | (low >> shift);
            (top as u64, low & ((1u128 << shift) - 1) != 0)
        };
        let (kept, rest) = (top >> 11, top & 0x7ff);
        let up = rest > 0x400 || (rest == 0x400 && (sticky || kept & 1 == 1));
        (kept + u64::from(up)) as f64 * 2f64.powi(i32::try_from(shift + 11).expect("small"))
    };
    // Python's int product of a size of 0 is 0, whatever the other's sign.
    if negative && magnitude != 0.0 {
        -magnitude
    } else {
        magnitude
    }
}

fn builtin_sum(values: &[f64]) -> f64 {
    cpython_math::builtin_sum(values.iter().copied()).unwrap_or(0.0)
}

#[cfg(test)]
thread_local! {
    /// The most placements that the last walk held at once, for
    /// `the_walk_holds_its_branch_alone`.
    static PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "mos_capacitors_tests.rs"]
mod tests;
