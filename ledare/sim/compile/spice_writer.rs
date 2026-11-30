// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a circuit's schematic modules (`circuit.proto`) as SPICE: `Names`,
//! exact half-to-even diffusion geometry, `SourceValue` formatting, exhaustive
//! device-kind writing (`spice_name`, `device_line`, `mosfet_line`,
//! `finger_lines`, `device_units`), and package-wide manufacturable
//! [`subcircuits`] (port of `ledare/sim/spice_writer.py`, Step 4d-1).
//!
//! Extracted SPICE modules (`SpiceCache`, `check_subckt`, `check_nets`,
//! `shift_external_spice`, and full `module_lines`) layer on top in Step 4d-2.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use circuit::devices::{self, Kind};
use circuit_rust_proto::ledare::{
    self as circuit_pb, Device, Module, Mosfet, Netlist, Package, PdkDiode, SourceValue, device,
    module, source_value,
};
use external_spice::Spice;
use pdk_rust_proto::ledare::{DiodeSpice, Pdk, Simulation, SourceDrain, SpiceGeometry, simulation};
use python_format::{float_repr, repr};

use crate::gradient::{self, Gradient, Parameter, Place, Polarity, Shifted};

/// What a netlist of a Monte Carlo sample writes of its devices' random values,
/// which the netlister deals (`spice_writer.py`'s `Sample`).
pub trait Sample {
    /// The instance parameters of `cell`'s random values for the units
    /// `indices` of `device`, a path of instances; `""` for a cell that
    /// doesn't vary.
    fn params(&mut self, cell: &str, device: &str, indices: &[usize]) -> String;

    /// Writes on each of `cards`, the words of `spice`'s element cards, that
    /// is a unit its random values; `prefix` is the path of the module's
    /// instance.
    fn deal(
        &mut self,
        module: &str,
        spice: &Spice,
        cards: &mut [Vec<String>],
        prefix: &str,
    ) -> Result<(), String>;
}

/// Unused SPICE identifiers, allocated in order, ignoring case
/// (`spice_writer.py`'s `_Names`).
#[derive(Clone, Debug, Default)]
pub struct Names {
    used: HashSet<String>,
}

impl Names {
    pub fn new<'a>(used: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            used: used.into_iter().map(str::to_lowercase).collect(),
        }
    }

    /// Allocates `base` if unused (case-insensitively), else `base_1`,
    /// `base_2`, ...
    pub fn alloc(&mut self, base: &str) -> String {
        let mut name = base.to_string();
        let mut suffix: usize = 0;
        while self.used.contains(&name.to_lowercase()) {
            suffix += 1;
            name = format!("{base}_{suffix}");
        }
        self.used.insert(name.to_lowercase());
        name
    }
}

/// Shift a finger with unused names for its gate and voltage source
/// (`spice_writer.py`'s `_shifted`).
pub(crate) fn shifted_with_names(
    gradient: &Gradient,
    place: &Place,
    instance: &str,
    nodes: [&str; 4],
    net_names: &mut Names,
    instance_names: &mut Names,
) -> Shifted {
    if gradient.parameter == Parameter::Threshold && place.polarity == gradient.polarity {
        let gate = net_names.alloc(&format!("{instance}_gradient_gate"));
        let source = instance_names.alloc(&format!("V{instance}_gradient"));
        return gradient::shifted(gradient, place, instance, nodes, Some(&gate), Some(&source));
    }
    gradient::shifted(gradient, place, instance, nodes, None, None)
}

/// Exact round-half-to-even (`round(Fraction(num, den))`) over unsigned
/// 128-bit integers without floating-point or overflow on `2 * remainder`.
pub fn round_half_to_even_u128(num: u128, den: u128) -> u128 {
    assert!(den > 0, "denominator must be positive");
    let q = num / den;
    let r = num % den;
    let diff = den - r;
    if r > diff || (r == diff && (q & 1) == 1) {
        q + 1
    } else {
        q
    }
}

/// Signed exact round-half-to-even (`round(Fraction(num, den))`).
pub fn round_half_to_even_i128(num: i128, den: i128) -> i128 {
    assert!(den != 0, "denominator must be nonzero");
    let neg = (num < 0) ^ (den < 0);
    let mag = round_half_to_even_u128(num.unsigned_abs(), den.unsigned_abs());
    let mag_i128 = i128::try_from(mag).expect("rounded magnitude fits in i128");
    if neg { -mag_i128 } else { mag_i128 }
}

/// `nm` nanometers as exact decimal micrometers, e.g. `420 -> "0.42"`.
/// With `places = 6`, square nanometers as square micrometers
/// (`spice_writer.py`'s `_micrometers`).
pub fn micrometers(nm: i128, places: u32) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let scale = 10u128.pow(places);
    let mag = nm.unsigned_abs();
    let whole = mag / scale;
    let fraction = mag % scale;
    if fraction == 0 {
        return format!("{sign}{whole}");
    }
    let width = places as usize;
    let frac = format!("{fraction:0width$}");
    let trimmed = frac.trim_end_matches('0');
    format!("{sign}{whole}.{trimmed}")
}

/// A device dimension in the unit the PDK's models expect (`_length`).
pub fn length(nm: i128, simulation: &Simulation) -> Result<String, String> {
    if simulation.length_unit_m == 1e-6 {
        Ok(micrometers(nm, 3))
    } else if simulation.length_unit_m == 1.0 {
        Ok(format!("{}u", micrometers(nm, 3)))
    } else {
        Err(format!(
            "unsupported length unit {} m",
            float_repr(simulation.length_unit_m)
        ))
    }
}

/// An area `num / den` (nm²), rounded half-to-even to whole square nanometers,
/// in the square of the unit the PDK's models expect (`_area`).
pub fn area(num: i128, den: i128, simulation: &Simulation) -> Result<String, String> {
    let text = micrometers(round_half_to_even_i128(num, den), 6);
    if simulation.length_unit_m == 1e-6 {
        Ok(text)
    } else if simulation.length_unit_m == 1.0 {
        Ok(format!("{text}p"))
    } else {
        Err(format!(
            "unsupported length unit {} m",
            float_repr(simulation.length_unit_m)
        ))
    }
}

/// Area and perimeter (nm², nm) of drain (`"d"`) and source (`"s"`) junctions.
pub type Junctions = [(&'static str, (i128, i128)); 2];

/// The area and perimeter (nm², nm) of the drain (`"d"`) and source (`"s"`)
/// diffusion of all of `m`'s fingers and multipliers in one row, returned in
/// Python dict insertion order: drain first, source second (`_source_drain`).
pub fn source_drain(m: &Mosfet, geometry: &SourceDrain) -> Result<Junctions, String> {
    if geometry.end_nm == 0 {
        return Err("the PDK has no source and drain geometry".to_string());
    }
    let shared = i128::from(geometry.shared_nm);
    let end = i128::from(geometry.end_nm);
    let width = i128::from(m.finger_width_nm);
    let gates = i128::from(m.fingers) * i128::from(m.multiplier);
    let (d_inner, d_ends, s_inner, s_ends) = if gates < 0 {
        (0, 0, 0, 0)
    } else if gates == 0 {
        (0, 0, 0, 1)
    } else if gates % 2 == 0 {
        (gates / 2, 0, gates / 2 - 1, 2)
    } else {
        (gates / 2, 1, gates / 2, 1)
    };
    let calc = |inner: i128, ends: i128| {
        (
            width * (shared * inner + end * ends),
            2 * inner * (width + shared) + 2 * ends * (width + end),
        )
    };
    Ok([("d", calc(d_inner, d_ends)), ("s", calc(s_inner, s_ends))])
}

/// Formats a [`SourceValue`] as SPICE text (`_source_value`).
pub fn source_value(value: &SourceValue) -> String {
    let mut parts = vec![format!("DC {}", float_repr(value.dc))];
    if value.ac_magnitude != 0.0 {
        parts.push(format!(
            "AC {} {}",
            float_repr(value.ac_magnitude),
            float_repr(value.ac_phase_degrees),
        ));
    }
    match &value.transient {
        Some(source_value::Transient::Pulse(p)) => {
            let nums = [
                p.initial, p.pulsed, p.delay_s, p.rise_s, p.fall_s, p.width_s, p.period_s,
            ];
            let body = nums
                .into_iter()
                .map(float_repr)
                .collect::<Vec<_>>()
                .join(" ");
            parts.push(format!("PULSE({body})"));
        }
        Some(source_value::Transient::Sine(s)) => {
            let nums = [
                s.offset,
                s.amplitude,
                s.frequency_hz,
                s.delay_s,
                s.damping_per_s,
            ];
            let body = nums
                .into_iter()
                .map(float_repr)
                .collect::<Vec<_>>()
                .join(" ");
            parts.push(format!("SIN({body})"));
        }
        Some(source_value::Transient::Pwl(pwl)) => {
            let body = pwl
                .points
                .iter()
                .map(|pt| format!("{} {}", float_repr(pt.time_s), float_repr(pt.value)))
                .collect::<Vec<_>>()
                .join(" ");
            parts.push(format!("PWL({body})"));
        }
        None => {}
    }
    parts.join(" ")
}

fn device_kind(device: &Device) -> Result<Kind, String> {
    devices::kind(device).ok_or_else(|| format!("device {} has no kind", repr(&device.name)))
}

fn spice_prefix(kind: Kind) -> &'static str {
    match kind {
        Kind::Mosfet => "M",
        Kind::PdkResistor | Kind::PdkCapacitor => "X",
        Kind::PdkDiode => "D",
        Kind::IdealResistor => "R",
        Kind::IdealCapacitor => "C",
        Kind::IdealInductor => "L",
        Kind::VoltageSource => "V",
        Kind::CurrentSource => "I",
        Kind::Vcvs => "E",
        Kind::Vccs => "G",
    }
}

fn diode_spice<'a>(diode: &PdkDiode, pdk: Option<&'a Pdk>) -> Result<&'a DiodeSpice, String> {
    let pdk = pdk.ok_or_else(|| format!("diode {} needs a PDK", diode.cell))?;
    pdk.diode_classes
        .iter()
        .find(|c| c.cell == diode.cell)
        .map(|c| &*c.spice)
        .ok_or_else(|| format!("{} has no diode cell {}", pdk.name, diode.cell))
}

/// The SPICE name of a device, e.g. `"XMP"` for MOSFET `MP` in SKY130
/// (`spice_writer.py`'s `spice_name`). Matches [`Kind`] exhaustively.
pub fn spice_name(device: &Device, pdk: Option<&Pdk>) -> Result<String, String> {
    let kind = device_kind(device)?;
    let prefix = match kind {
        Kind::Mosfet => {
            let pdk = pdk.ok_or_else(|| format!("device {} needs a PDK", device.name))?;
            let subcircuit =
                pdk.simulation.mosfet_form.as_known() == Some(simulation::MosfetForm::SUBCIRCUIT);
            if subcircuit { "X" } else { spice_prefix(kind) }
        }
        Kind::PdkDiode => {
            let Some(device::Kind::PdkDiode(diode)) = &device.kind else {
                unreachable!("device_kind returned PdkDiode");
            };
            if diode_spice(diode, pdk)?.subcircuit {
                "X"
            } else {
                spice_prefix(kind)
            }
        }
        Kind::PdkResistor
        | Kind::PdkCapacitor
        | Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs => spice_prefix(kind),
    };
    Ok(format!("{prefix}{}", device.name))
}

/// The SPICE line of MOSFET `m` as instance `name` on `nets` (`_mosfet_line`).
pub fn mosfet_line(
    name: &str,
    nets: &str,
    m: &Mosfet,
    pdk: &Pdk,
    one_finger: bool,
    scale: f64,
) -> Result<String, String> {
    let simulation = &*pdk.simulation;
    let finger_width = i128::from(m.finger_width_nm);
    let m_fingers = i128::from(m.fingers);
    let m_mult = i128::from(m.multiplier);
    let (width, fingers, multiplier, share) = if one_finger {
        (finger_width, 1, 1, m_fingers * m_mult)
    } else if simulation.fingers_as_devices {
        let total = m_fingers * m_mult;
        (finger_width, 1, total, total)
    } else {
        (finger_width * m_fingers, m_fingers, m_mult, m_mult)
    };
    if share <= 0 {
        return Err(format!("MOSFET {name} has non-positive share {share}"));
    }
    let count = if scale == 1.0 {
        multiplier.to_string()
    } else {
        float_repr((multiplier as f64) * scale)
    };
    let mut line = format!(
        "{name} {nets} {} w={} l={} nf={fingers} m={count}",
        m.cell,
        length(width, simulation)?,
        length(i128::from(m.length_nm), simulation)?,
    );
    for (terminal, (sd_area, sd_perimeter)) in source_drain(m, &pdk.source_drain)? {
        let a = area(sd_area, share, simulation)?;
        let p = length(round_half_to_even_i128(sd_perimeter, share), simulation)?;
        line.push_str(&format!(" a{terminal}={a} p{terminal}={p}"));
    }
    if !simulation.mosfet_parallel_param.is_empty() {
        line.push_str(&format!(
            " {}={multiplier}",
            simulation.mosfet_parallel_param
        ));
    }
    Ok(line)
}

/// MOSFET `device` written a finger at a time, shifted by `gradient`
/// (`_finger_lines`).
#[allow(clippy::too_many_arguments)]
pub fn finger_lines(
    device: &Device,
    net: &HashMap<String, String>,
    pdk: &Pdk,
    places: &[&Place],
    gradient: &Gradient,
    net_names: &mut Names,
    instance_names: &mut Names,
    mut mismatch: Option<&mut dyn Sample>,
    identity: &str,
) -> Result<Vec<String>, String> {
    let Some(device::Kind::Mosfet(m)) = &device.kind else {
        return Err(format!("device {} is not a MOSFET", device.name));
    };
    let count = i64::from(m.fingers) * i64::from(m.multiplier);
    if i64::try_from(places.len()).ok() != Some(count) {
        return Err(format!(
            "{} has {count} fingers in the schematic, but {} places",
            device.name,
            places.len(),
        ));
    }
    let polarity = if m.polarity.as_known() == Some(circuit_pb::Polarity::PMOS) {
        Polarity::Pmos
    } else {
        Polarity::Nmos
    };
    if places.iter().any(|p| p.polarity != polarity) {
        return Err(format!(
            "{} is {}, but not its places",
            device.name,
            polarity.upper(),
        ));
    }
    let name = spice_name(device, Some(pdk))?;
    let lookup = |k: &str| {
        net.get(k)
            .map(String::as_str)
            .ok_or_else(|| format!("unknown net {}", repr(k)))
    };
    let nodes = [lookup(&m.d)?, lookup(&m.g)?, lookup(&m.s)?, lookup(&m.b)?];
    let mut sorted: Vec<&Place> = places.to_vec();
    sorted.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal))
    });
    let mut lines = Vec::new();
    for (index, place) in sorted.into_iter().enumerate() {
        let finger = instance_names.alloc(&format!("{name}_f{index}"));
        let shifted =
            shifted_with_names(gradient, place, &finger, nodes, net_names, instance_names);
        let shifted_nets = shifted.nodes.join(" ");
        let mut line = mosfet_line(&finger, &shifted_nets, m, pdk, true, shifted.scale)?;
        if let Some(sample) = mismatch.as_deref_mut() {
            line.push_str(&sample.params(&m.cell, identity, &[index]));
        }
        lines.push(line);
        lines.extend(shifted.lines);
    }
    Ok(lines)
}

#[allow(clippy::too_many_arguments)]
fn passive_line(
    name: &str,
    nets: &str,
    cell: &str,
    width_nm: i64,
    length_nm: i64,
    multiplier: i32,
    spice: &SpiceGeometry,
    simulation: &Simulation,
) -> Result<String, String> {
    let mut line = format!("{name} {nets} {cell}");
    if !spice.width.is_empty() {
        line.push_str(&format!(
            " {}={}",
            spice.width,
            length(i128::from(width_nm), simulation)?
        ));
    }
    line.push_str(&format!(
        " {}={}",
        spice.length,
        length(i128::from(length_nm), simulation)?
    ));
    line.push_str(&format!(" m={multiplier}"));
    if !spice.parallel.is_empty() {
        line.push_str(&format!(" {}={multiplier}", spice.parallel));
    }
    Ok(line)
}

/// The SPICE line for one device of a netlist module (`_device_line`).
/// Matches [`Kind`] exhaustively with no `_` arm.
pub fn device_line(
    device: &Device,
    net: &HashMap<String, String>,
    pdk: Option<&Pdk>,
) -> Result<String, String> {
    let kind = device_kind(device)?;
    let name = spice_name(device, pdk)?;
    let terminals = devices::terminals(device).map_err(|e| e.to_string())?;
    let mut net_parts = Vec::with_capacity(terminals.len());
    for (_, terminal_net) in terminals {
        let mapped = net
            .get(terminal_net)
            .ok_or_else(|| format!("unknown net {}", repr(terminal_net)))?;
        net_parts.push(mapped.as_str());
    }
    let nets = net_parts.join(" ");
    let Some(value) = &device.kind else {
        unreachable!("device_kind checked device.kind");
    };
    match kind {
        Kind::Mosfet => {
            let pdk = pdk.ok_or_else(|| format!("device {} needs a PDK", device.name))?;
            let device::Kind::Mosfet(m) = value else {
                unreachable!()
            };
            mosfet_line(&name, &nets, m, pdk, false, 1.0)
        }
        Kind::PdkResistor => {
            let pdk = pdk.ok_or_else(|| format!("device {} needs a PDK", device.name))?;
            let device::Kind::PdkResistor(r) = value else {
                unreachable!()
            };
            let spice = pdk
                .resistor_classes
                .iter()
                .find(|c| c.cell == r.cell)
                .map(|c| &*c.spice)
                .ok_or_else(|| format!("{} has no pdk_resistor cell {}", pdk.name, r.cell))?;
            passive_line(
                &name,
                &nets,
                &r.cell,
                r.width_nm,
                r.length_nm,
                r.multiplier,
                spice,
                &pdk.simulation,
            )
        }
        Kind::PdkCapacitor => {
            let pdk = pdk.ok_or_else(|| format!("device {} needs a PDK", device.name))?;
            let device::Kind::PdkCapacitor(c) = value else {
                unreachable!()
            };
            let spice = pdk
                .capacitor_classes
                .iter()
                .find(|cl| cl.cell == c.cell)
                .map(|cl| &*cl.spice)
                .ok_or_else(|| format!("{} has no pdk_capacitor cell {}", pdk.name, c.cell))?;
            passive_line(
                &name,
                &nets,
                &c.cell,
                c.width_nm,
                c.length_nm,
                c.multiplier,
                spice,
                &pdk.simulation,
            )
        }
        Kind::PdkDiode => {
            let device::Kind::PdkDiode(diode) = value else {
                unreachable!()
            };
            let spice = diode_spice(diode, pdk)?;
            let pdk = pdk.expect("diode_spice requires a PDK");
            let area_nm2 = i128::from(diode.width_nm) * i128::from(diode.length_nm);
            let perim_nm = 2 * (i128::from(diode.width_nm) + i128::from(diode.length_nm));
            Ok(format!(
                "{name} {nets} {} {}={} {}={}",
                diode.cell,
                spice.area,
                area(area_nm2, 1, &pdk.simulation)?,
                spice.perimeter,
                length(perim_nm, &pdk.simulation)?,
            ))
        }
        Kind::IdealResistor => {
            let device::Kind::IdealResistor(r) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", float_repr(r.ohms)))
        }
        Kind::IdealCapacitor => {
            let device::Kind::IdealCapacitor(c) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", float_repr(c.farads)))
        }
        Kind::IdealInductor => {
            let device::Kind::IdealInductor(l) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", float_repr(l.henries)))
        }
        Kind::VoltageSource => {
            let device::Kind::VoltageSource(v) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", source_value(&v.value)))
        }
        Kind::CurrentSource => {
            let device::Kind::CurrentSource(i) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", source_value(&i.value)))
        }
        Kind::Vcvs => {
            let device::Kind::Vcvs(e) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", float_repr(e.gain)))
        }
        Kind::Vccs => {
            let device::Kind::Vccs(g) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", float_repr(g.siemens)))
        }
    }
}

/// The cell of `device` and its number of units for Monte Carlo mismatch
/// dealing (`spice_writer.py`'s `device_units`). Matches [`Kind`] exhaustively.
pub fn device_units(device: &Device) -> Result<Option<(String, usize)>, String> {
    let kind = device_kind(device)?;
    let Some(value) = &device.kind else {
        unreachable!("device_kind checked device.kind");
    };
    match kind {
        Kind::Mosfet => {
            let device::Kind::Mosfet(m) = value else {
                unreachable!()
            };
            let count = (i64::from(m.fingers) * i64::from(m.multiplier)).max(0) as usize;
            Ok(Some((m.cell.clone(), count)))
        }
        Kind::PdkResistor => {
            let device::Kind::PdkResistor(r) = value else {
                unreachable!()
            };
            Ok(Some((r.cell.clone(), r.multiplier.max(0) as usize)))
        }
        Kind::PdkCapacitor => {
            let device::Kind::PdkCapacitor(c) = value else {
                unreachable!()
            };
            Ok(Some((c.cell.clone(), c.multiplier.max(0) as usize)))
        }
        Kind::PdkDiode
        | Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs => Ok(None),
    }
}

pub(crate) fn check_case_insensitive<'a>(
    where_: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<(), String> {
    let mut seen: HashMap<String, &'a str> = HashMap::new();
    for name in names {
        let other = *seen.entry(name.to_lowercase()).or_insert(name);
        if other != name {
            return Err(format!(
                "{where_}: {} and {} differ only in case, which SPICE does not distinguish",
                repr(other),
                repr(name),
            ));
        }
    }
    Ok(())
}

/// The SPICE subcircuit of each module, by module name (`subckt_names`).
pub fn subckt_names(package: &Package) -> Result<HashMap<String, String>, String> {
    let mut order: Vec<&str> = Vec::with_capacity(package.modules.len());
    let mut subckts: HashMap<String, String> = HashMap::with_capacity(package.modules.len());
    for m in &package.modules {
        let subckt = match &m.body {
            Some(module::Body::ExternalSpice(ext)) => ext.subckt.as_str(),
            _ => m.name.as_str(),
        };
        if !subckts.contains_key(&m.name) {
            order.push(m.name.as_str());
        }
        subckts.insert(m.name.clone(), subckt.to_string());
    }
    let mut seen: HashMap<String, &str> = HashMap::new();
    for module_name in order {
        let subckt = &subckts[module_name];
        let other = *seen.entry(subckt.to_lowercase()).or_insert(module_name);
        if other != module_name {
            return Err(format!(
                "modules {other} and {module_name} are both subcircuit {}, or \
                 differ only in case, which SPICE does not distinguish",
                repr(subckt),
            ));
        }
    }
    Ok(subckts)
}

/// Checks that ngspice reads `subckt` as written (`_check_subckt`).
pub fn check_subckt(module: &str, subckt: &str) -> Result<(), String> {
    if let Some(reserved) = external_spice::reserved_subcircuit(subckt) {
        return Err(format!(
            "{module}: its subcircuit is named {}, {reserved}; rename it",
            repr(subckt),
        ));
    }
    Ok(())
}

/// Checks that ngspice reads each net in `nets` as a net of `module`'s own
/// (`_check_nets`): none named `temper` in any case, and none with a `.` whose
/// prefix matches an `X`/`x` instance line in `lines`.
pub fn check_nets<'a>(
    module: &str,
    nets: impl IntoIterator<Item = &'a str>,
    lines: &[String],
) -> Result<(), String> {
    let mut calls: HashMap<String, &str> = HashMap::new();
    for line in lines {
        if (line.starts_with('X') || line.starts_with('x'))
            && let Some(first) = line.split_whitespace().next()
        {
            calls.insert(first.to_lowercase(), first);
        }
    }
    for name in nets {
        if name.eq_ignore_ascii_case("temper") {
            return Err(format!(
                "{module}: ngspice crashes on a net named {}, which it reads \
                 as an expression's temperature; rename it",
                repr(name),
            ));
        }
        if let Some((first, _)) = name.split_once('.')
            && let Some(call) = calls.get(&first.to_lowercase())
        {
            return Err(format!(
                "{module}: the net {} is named as a node inside {call}, \
                 which ngspice would join it to; rename it",
                repr(name),
            ));
        }
    }
    Ok(())
}

fn schematic_subckt_lines(
    module: &Module,
    pdk: &Pdk,
    ports: &HashMap<String, Vec<String>>,
    subckts: &HashMap<String, String>,
) -> Result<Vec<String>, String> {
    let empty_netlist = Netlist::default();
    let netlist = match &module.body {
        Some(module::Body::Netlist(n)) => n,
        Some(module::Body::ExternalSpice(_)) => {
            return Err(format!(
                "{}: external SPICE subcircuits require module_lines (Step 4d-2)",
                module.name
            ));
        }
        None => &empty_netlist,
    };
    check_case_insensitive(&module.name, netlist.nets.iter().map(String::as_str))?;
    check_case_insensitive(
        &module.name,
        netlist
            .instances
            .iter()
            .map(|i| i.name.as_str())
            .chain(netlist.devices.iter().map(|d| d.name.as_str())),
    )?;
    let net: HashMap<String, String> = netlist
        .nets
        .iter()
        .map(|n| (n.clone(), n.clone()))
        .collect();
    for name in &netlist.nets {
        let lower = name.to_lowercase();
        if lower == "gnd" || lower == "0" {
            return Err(format!(
                "{}: SPICE treats a net named {} as global ground; rename it (e.g. vss)",
                module.name,
                repr(name),
            ));
        }
    }
    check_subckt(&module.name, &module.name)?;
    let port_list = module
        .ports
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut lines = vec![format!(".subckt {} {port_list}", module.name)];
    for instance in &netlist.instances {
        let connections: HashMap<&str, &str> = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        let mod_ports = ports
            .get(&instance.module)
            .ok_or_else(|| format!("unknown module {}", repr(&instance.module)))?;
        let subckt = subckts
            .get(&instance.module)
            .ok_or_else(|| format!("unknown subcircuit for module {}", repr(&instance.module)))?;
        let mut conn_nets = Vec::with_capacity(mod_ports.len());
        for port_name in mod_ports {
            let wire = connections.get(port_name.as_str()).ok_or_else(|| {
                format!(
                    "instance {} missing connection for port {}",
                    instance.name,
                    repr(port_name)
                )
            })?;
            let mapped = net
                .get(*wire)
                .ok_or_else(|| format!("unknown net {}", repr(wire)))?;
            conn_nets.push(mapped.as_str());
        }
        lines.push(format!(
            "X{} {} {subckt}",
            instance.name,
            conn_nets.join(" ")
        ));
    }
    for device in &netlist.devices {
        lines.push(device_line(device, &net, Some(pdk))?);
    }
    check_nets(
        &module.name,
        netlist.nets.iter().map(String::as_str),
        &lines,
    )?;
    lines.push(format!(".ends {}", module.name));
    Ok(lines)
}

/// The SPICE text of every manufacturable schematic module of `package` as a
/// subcircuit (`spice_writer.py`'s `subcircuits`).
pub fn subcircuits(package: &Package, pdk: &Pdk) -> Result<String, String> {
    let ideal: Vec<&str> = package
        .modules
        .iter()
        .filter(|m| m.kind.as_known() != Some(module::Kind::MANUFACTURABLE))
        .map(|m| m.name.as_str())
        .collect();
    if !ideal.is_empty() {
        return Err(format!("{} cannot be manufactured", ideal.join(", ")));
    }
    let ports: HashMap<String, Vec<String>> = package
        .modules
        .iter()
        .map(|m| {
            (
                m.name.clone(),
                m.ports.iter().map(|p| p.name.clone()).collect(),
            )
        })
        .collect();
    let subckts = subckt_names(package)?;
    let mut lines = Vec::new();
    for module in &package.modules {
        lines.extend(schematic_subckt_lines(module, pdk, &ports, &subckts)?);
        lines.push(String::new());
    }
    Ok(lines.join("\n"))
}
