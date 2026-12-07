// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The device sizes' check of a block's circuit: each device whose sizes its
//! class doesn't allow, in the sign-off report's findings
//! (decisions/signoff.md, "A device's sizes are held to what its class
//! allows, from the circuit, ..."). The sign-off program runs it on a block's
//! circuit by the PDK's answer and its models' bins; its tests of circuits read
//! this package's fixtures (device_sizes_fixtures_test.rs;
//! proposals/done/layout_in_rust.md, step 15j).
//!
//! A transistor's finger width and length must lie within a bin of its cell's
//! models (ledare/pdk/model_bins.proto), where ngspice finds a model for it,
//! where the PDK answers its class by them (`ClassSizes.model_bins`); a
//! resistor's or a capacitor's width, length and area, each strip's or unit's,
//! within the sizes that its class's source states (`SizeLimits`). A class that
//! the PDK answers unchecked holds nothing.
//!
//! It reads the circuit alone, flat, as the well bias does (the crate
//! `well_bias`): the block's own module and the modules that it places, at
//! every level. The layout draws each device at the circuit's sizes, which LVS
//! holds the extracted devices to, so the circuit's sizes are the drawn ones. A
//! module of cards, whose devices it can't see, a device of a class that
//! the answer doesn't name, and a transistor whose cell has no bins are its
//! errors. Its item is the device, by its path as every item that names a
//! device names it (`items.device`: "M3", "X1:M3"). The rule states sizes, not
//! a figure that a ratio could hold, so a finding has value, limit and ratio 0,
//! and every one falls short; its `context` says which of the device's sizes
//! its class doesn't allow, and what the class allows, and its `devices` the
//! device, so that the sign-off view can show it. The answer says whether
//! it runs: by the classes' sizes (`limits`); a hazard that a deck answers is
//! DRC's, and one that is unchecked the report lists without a finding.
//!
//! A transistor's finger width and length must lie within a bin of its cell's
//! models (ledare/pdk/model_bins.proto), where the PDK answers its class by
//! them; a resistor's, a capacitor's or a diode's width, length and area within
//! the sizes that its class's source states. It reads the circuit alone, flat,
//! with a stack of its own. Sizes are held as Python's ints are, past 64 bits
//! where a sum or a product goes there, and written as Python's floats are.
//! Whether a cell's bins cover a rectangle is found once a cell, however many
//! of its transistors fall outside them
//! (`a_cells_bins_are_read_once_for_its_transistors`).

use std::collections::HashMap;

use buffa::Message;
use circuit::modules::Modules;
use circuit_rust_proto::ledare::{Device, Mosfet, Package, device, module};
use model_bins_rust_proto::ledare::{CellBins, ModelBin, ModelBins};
use report_rust_proto::ledare::SignoffFinding;
use signoff_items::{ROOT, Walk};
use signoff_rust_proto::ledare::__buffa::oneof::class_sizes::Allowed;
use signoff_rust_proto::ledare::__buffa::oneof::device_sizes::Answer;
use signoff_rust_proto::ledare::{ClassSizes, DeviceSizes};

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "device_sizes";

/// Why the check can't measure a circuit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A module of cards, a device of a class that the answer doesn't
    /// name, a device of no kind, or a transistor whose cell has no bins:
    /// the check's own error (`DeviceSizesError`), in its words.
    Sizes(String),
    /// A module that the package doesn't have, by its name, where the
    /// Python's `modules[name]` raised a `KeyError`.
    Missing(String),
    /// Two devices of one item that differ, which the Python's `sorted` of
    /// items and devices couldn't order, a `TypeError`, in its words.
    Unorderable,
    /// A transistor of a cell with no bins at all, of which the Python's
    /// rectangle read the first, an `IndexError`, in its words.
    NoBins,
    /// A module placed within itself, where the Python's recursion raised
    /// a `RecursionError`.
    Recursion,
}

/// The device sizes' findings of the circuit `package`, its top module the
/// block's: each device whose sizes its class doesn't allow, by the PDK's
/// answer, `hazard`, and its cells' models' bins, `bins`, by its item; none
/// where the PDK doesn't answer the hazard by its classes' sizes.
pub fn findings(
    package: &Package,
    hazard: &DeviceSizes,
    bins: &ModelBins,
) -> Result<Vec<SignoffFinding>, Error> {
    let Some(Answer::Limits(limits)) = &hazard.answer else {
        return Ok(Vec::new());
    };
    let by_class = |classes: &'_ [ClassSizes]| -> HashMap<String, ClassSizes> {
        classes
            .iter()
            .map(|c| (c.device_class.clone(), c.clone()))
            .collect()
    };
    let (mosfets, resistors, capacitors, diodes) = (
        by_class(&limits.mosfets),
        by_class(&limits.resistors),
        by_class(&limits.capacitors),
        by_class(&limits.diodes),
    );
    let cells: HashMap<&str, &CellBins> = bins.cells.iter().map(|c| (c.cell.as_str(), c)).collect();
    let mut rectangles: HashMap<&str, Option<ModelBin>> = HashMap::new();
    let mut found = Vec::new();
    for (item, device) in devices(package)? {
        let (sizes, context) = match &device.kind {
            Some(device::Kind::Mosfet(m)) => {
                let sizes = class(&mosfets, &m.device_class, &item)?;
                let context = mosfet(sizes, &cells, &mut rectangles, m, &item)?;
                (sizes, context)
            }
            Some(device::Kind::PdkResistor(r)) => {
                let sizes = class(&resistors, &r.device_class, &item)?;
                (sizes, passive(sizes, r.width_nm, r.length_nm, "width"))
            }
            Some(device::Kind::PdkCapacitor(c)) => {
                let sizes = class(&capacitors, &c.device_class, &item)?;
                (sizes, passive(sizes, c.width_nm, c.length_nm, "width"))
            }
            Some(device::Kind::PdkDiode(d)) => {
                let sizes = class(&diodes, &d.device_class, &item)?;
                (sizes, passive(sizes, d.width_nm, d.length_nm, "width"))
            }
            // An ideal element, which only a testbench module holds, of no
            // class of the PDK's.
            Some(
                device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::VoltageSource(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            ) => continue,
            None => {
                return Err(Error::Sizes(format!(
                    "{item} is a device of kind None, whose sizes the check doesn't know"
                )));
            }
        };
        if !context.is_empty() {
            found.push(SignoffFinding {
                hazard: HAZARD.to_owned(),
                devices: vec![item.clone()],
                item,
                source: sizes.source.clone(),
                guideline: hazard.guideline,
                context,
                ..Default::default()
            });
        }
    }
    Ok(found)
}

/// Each device of the circuit `package`'s top module and of the modules
/// that it places, at every level, by its item, in the order of their
/// items: the devices of a module, then its instances', depth first, as
/// device_sizes.py's walk gave them, and its errors so.
fn devices(package: &Package) -> Result<Vec<(String, &Device)>, Error> {
    let modules = Modules::of(package);
    let module_named = |name: &str| {
        modules
            .get(name)
            .ok_or_else(|| Error::Missing(name.to_owned()))
    };
    let top = module_named(&package.top)?;
    let mut found = Vec::new();
    let mut walk: Walk<'_, &str, (Option<&str>, usize)> = Walk::new((None, ROOT));
    while let Some((name, at)) = walk.visit() {
        let module = match name {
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
            return Err(Error::Sizes(format!(
                "{what} SPICE text ({}), whose devices the check can't see",
                module.name
            )));
        };
        if !netlist.devices.is_empty() {
            let path = walk.path(at);
            for device in &netlist.devices {
                found.push((signoff_items::device(&path, &device.name), device));
            }
        }
        for instance in netlist.instances.iter().rev() {
            let inner = walk.place(at, instance.name.as_str());
            walk.push((Some(instance.module.as_str()), inner));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    // Python's `sorted` of (item, device) pairs compared two devices of one
    // item, which it can't order unless they are equal, as protobuf's
    // messages compare, by their bytes: a NaN is its own.
    if found.windows(2).any(|pair| {
        pair[0].0 == pair[1].0 && pair[0].1.encode_to_vec() != pair[1].1.encode_to_vec()
    }) {
        return Err(Error::Unorderable);
    }
    Ok(found)
}

/// The answer of class `name`, of device `item`; an error where the PDK's
/// answer names no such class.
fn class<'a>(
    classes: &'a HashMap<String, ClassSizes>,
    name: &str,
    item: &str,
) -> Result<&'a ClassSizes, Error> {
    classes.get(name).ok_or_else(|| {
        Error::Sizes(format!(
            "{item} is of class {}, which the PDK's answer doesn't name",
            ledare_literals::quoted(name)
        ))
    })
}

/// `nm` nanometres in um, as Python's `f"{nm / 1000:g} um"` writes them.
fn um(nm: i128) -> String {
    format!(
        "{} um",
        python_format::format_g(python_format::true_divide_wide(nm, 1000))
    )
}

/// `nm2` square nanometres in um^2, as Python's `f"{nm2 / 1e6:g} um^2"`
/// writes them.
fn um2(nm2: i128) -> String {
    format!("{} um^2", python_format::format_g(nm2 as f64 / 1e6))
}

/// What of transistor `m`, `item`, its class, `sizes`, doesn't allow, by
/// its cells' bins, `cells`; empty where it allows it all. Each cell's
/// rectangle is found once, in `rectangles`.
fn mosfet<'a>(
    sizes: &ClassSizes,
    cells: &HashMap<&'a str, &'a CellBins>,
    rectangles: &mut HashMap<&'a str, Option<ModelBin>>,
    m: &Mosfet,
    item: &str,
) -> Result<String, Error> {
    match &sizes.allowed {
        Some(Allowed::Sizes(_)) => {
            return Ok(passive(
                sizes,
                m.finger_width_nm,
                m.length_nm,
                "finger width",
            ));
        }
        Some(Allowed::ModelBins(_)) => {}
        _ => return Ok(String::new()),
    }
    let Some((&cell, &bins)) = cells.get_key_value(m.cell.as_str()) else {
        return Err(Error::Sizes(format!(
            "{item}'s cell, {}, has no bins in the PDK's models",
            m.cell
        )));
    };
    let (width, length) = (m.finger_width_nm, m.length_nm);
    if bins.unbinned || bins.bins.iter().any(|b| holds(b, width, length)) {
        return Ok(String::new());
    }
    if bins.bins.is_empty() {
        return Err(Error::NoBins);
    }
    let whole = rectangles
        .entry(cell)
        .or_insert_with(|| rectangle(&bins.bins))
        .clone();
    let held = if whole.is_some() {
        format!("whose {} bins hold", bins.bins.len())
    } else {
        "of which the nearest holds".to_owned()
    };
    let near = whole.unwrap_or_else(|| nearest(&bins.bins, width, length).clone());
    let i = i128::from;
    Ok(format!(
        "its fingers, {} wide and {} long, are in no bin of {}'s models, {held} fingers from \
         {} to {} wide and from {} to {} long",
        um(i(width)),
        um(i(length)),
        m.cell,
        um(i(near.min_width_nm)),
        um(i(near.max_width_nm)),
        um(i(near.min_length_nm)),
        um(i(near.max_length_nm)),
    ))
}

/// Whether bin `b` holds a finger `width` wide and `length` long.
fn holds(b: &ModelBin, width: i64, length: i64) -> bool {
    count();
    (b.min_width_nm..=b.max_width_nm).contains(&width)
        && (b.min_length_nm..=b.max_length_nm).contains(&length)
}

/// The union of `bins`, none empty, where it is a rectangle, as a bin;
/// none where it isn't: where some size between their least and their most
/// is in no bin. Each stretch between two ends holds the same bins
/// throughout, so its first size stands for it.
fn rectangle(bins: &[ModelBin]) -> Option<ModelBin> {
    let ends = |least: fn(&ModelBin) -> i64, most: fn(&ModelBin) -> i64| {
        let mut ends: Vec<i128> = bins
            .iter()
            .flat_map(|b| [i128::from(least(b)), i128::from(most(b)) + 1])
            .collect();
        ends.sort_unstable();
        ends.dedup();
        ends
    };
    let widths = ends(|b| b.min_width_nm, |b| b.max_width_nm);
    let lengths = ends(|b| b.min_length_nm, |b| b.max_length_nm);
    for &width in &widths[..widths.len() - 1] {
        for &length in &lengths[..lengths.len() - 1] {
            let held = bins.iter().any(|b| {
                count();
                (i128::from(b.min_width_nm)..=i128::from(b.max_width_nm)).contains(&width)
                    && (i128::from(b.min_length_nm)..=i128::from(b.max_length_nm)).contains(&length)
            });
            if !held {
                return None;
            }
        }
    }
    let narrow = |end: i128| i64::try_from(end).expect("an end of a bin's");
    Some(ModelBin {
        min_width_nm: narrow(widths[0]),
        max_width_nm: narrow(widths[widths.len() - 1] - 1),
        min_length_nm: narrow(lengths[0]),
        max_length_nm: narrow(lengths[lengths.len() - 1] - 1),
        ..Default::default()
    })
}

/// The bin of `bins`, none empty, nearest a finger `width` wide and
/// `length` long: the one that it falls short of by the fewest nanometres,
/// its width's and its length's together, the first of those as near.
fn nearest(bins: &[ModelBin], width: i64, length: i64) -> &ModelBin {
    let (width, length) = (i128::from(width), i128::from(length));
    let short = |b: &ModelBin| {
        let (w0, w1) = (i128::from(b.min_width_nm), i128::from(b.max_width_nm));
        let (l0, l1) = (i128::from(b.min_length_nm), i128::from(b.max_length_nm));
        0.max(w0 - width).max(width - w1) + 0.max(l0 - length).max(length - l1)
    };
    let mut near = &bins[0];
    let mut least = short(near);
    for b in &bins[1..] {
        let s = short(b);
        if s < least {
            (near, least) = (b, s);
        }
    }
    near
}

/// A size that a class bounds: its name, its value, its least and its
/// most, 0 where the class states none, and how it is written.
type Bounded<'a> = (&'a str, i128, i64, i64, fn(i128) -> String);

/// What of a device `width` wide and `length` long its class, `sizes`,
/// doesn't allow, each of its sizes that falls short, its area the two's
/// product, with what the class allows, its width named `named`; empty
/// where it allows it all.
fn passive(sizes: &ClassSizes, width: i64, length: i64, named: &str) -> String {
    let Some(Allowed::Sizes(s)) = &sizes.allowed else {
        return String::new();
    };
    let name = &sizes.device_class;
    let mut wrong: Vec<String> = Vec::new();
    if !s.widths_nm.is_empty() && !s.widths_nm.contains(&width) {
        let allowed: Vec<String> = s.widths_nm.iter().map(|&w| um(i128::from(w))).collect();
        wrong.push(format!(
            "its {named}, {}, isn't one that {name} allows, {}",
            um(i128::from(width)),
            allowed.join(", ")
        ));
    }
    let area = i128::from(width) * i128::from(length);
    let checks: [Bounded; 3] = [
        (named, i128::from(width), s.min_width_nm, s.max_width_nm, um),
        (
            "length",
            i128::from(length),
            s.min_length_nm,
            s.max_length_nm,
            um,
        ),
        ("area", area, s.min_area_nm2, s.max_area_nm2, um2),
    ];
    for (what, value, least, most, unit) in checks {
        if least != 0 && value < i128::from(least) {
            wrong.push(format!(
                "its {what}, {}, is below the least that {name} allows, {}",
                unit(value),
                unit(i128::from(least))
            ));
        }
        if most != 0 && value > i128::from(most) {
            wrong.push(format!(
                "its {what}, {}, is above the most that {name} allows, {}",
                unit(value),
                unit(i128::from(most))
            ));
        }
    }
    wrong.join("; ")
}

#[cfg(test)]
thread_local! {
    /// How many times a bin has been compared with a size, for
    /// `a_cells_bins_are_read_once_for_its_transistors`.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a bin compared with a size.
fn count() {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "device_sizes_tests.rs"]
mod tests;
