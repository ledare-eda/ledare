// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a circuit's modules (`circuit.proto`) as SPICE: `Names`, exact
//! half-to-even diffusion geometry, `SourceValue` formatting, exhaustive
//! device-kind writing (`spice_name`, `device_line`, `mosfet_line`,
//! `finger_lines`, `device_units`), bounded per-batch [`SpiceCache`] of the
//! written cards of modules of cards (`body_of`, `check_subckt`, `check_nets`,
//! `shift_cards`), full [`module_lines`], and package-wide
//! manufacturable [`subcircuits`], a layout's reference netlist's
//! (ledare/toolbox/lvs/reference_netlist.rs).

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use buffa::Message;
use card_format_rust_proto::ledare::toolbox::spice::{CardFormat, card_format};
use circuit::devices::{self, Kind};
use circuit_rust_proto::ledare::{
    self as circuit_pb, Device, Module, Mosfet, Netlist, Package, PdkDiode, SourceValue, Switch,
    device, module, port, source_value,
};
use ledare_literals::quoted;
use magic_netlist::Vocabulary;
use pdk_rust_proto::ledare::{DiodeSpice, FlaredSourceDrain, SourceDrain, SpiceGeometry};

use crate::body::{self, Body};
use crate::gradient::{self, Gradient, Parameter, Place, Polarity, Shifted};
use crate::process::Process;
use crate::stress::{self, Mosfets, Stressed};

/// What a netlist of a Monte Carlo sample writes of its devices' random values,
/// which the netlister deals.
pub trait Sample {
    /// The instance parameters of `cell`'s random values for the units
    /// `indices` of `device`, a path of instances; `""` for a cell that
    /// doesn't vary.
    fn params(&mut self, cell: &str, device: &str, indices: &[i32]) -> Result<String, String>;

    /// Writes on each of `cards`, the words of `body`'s cards, that is a
    /// unit its random values; `prefix` is the path of the module's
    /// instance.
    fn deal(
        &mut self,
        module: &str,
        body: &Body,
        cards: &mut [Vec<String>],
        prefix: &str,
    ) -> Result<(), String>;
}

/// Unused SPICE identifiers, allocated in order, ignoring
/// case.
#[derive(Clone, Debug, Default)]
pub struct Names {
    used: HashSet<String>,
}

impl Names {
    pub fn new<'a>(used: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            used: used.into_iter().map(str::to_ascii_lowercase).collect(),
        }
    }

    /// Allocates `base` if unused (case-insensitively), else `base_1`,
    /// `base_2`, ...
    pub fn alloc(&mut self, base: &str) -> String {
        let mut name = base.to_string();
        let mut suffix: usize = 0;
        while self.used.contains(&name.to_ascii_lowercase()) {
            suffix += 1;
            name = format!("{base}_{suffix}");
        }
        self.used.insert(name.to_ascii_lowercase());
        name
    }
}

/// Shift a finger with unused names for its gate and voltage
/// source.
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
/// With `places = 6`, square nanometers as square
/// micrometers.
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
pub fn length(nm: i128, cards: &CardFormat) -> Result<String, String> {
    if cards.length_unit_m == 1e-6 {
        Ok(micrometers(nm, 3))
    } else if cards.length_unit_m == 1.0 {
        Ok(format!("{}u", micrometers(nm, 3)))
    } else {
        Err(format!(
            "unsupported length unit {} m",
            ledare_literals::float(cards.length_unit_m)
        ))
    }
}

/// An area `num / den` (nm²), rounded half-to-even to whole square nanometers,
/// in the square of the unit the PDK's models expect (`_area`).
pub fn area(num: i128, den: i128, cards: &CardFormat) -> Result<String, String> {
    let text = micrometers(round_half_to_even_i128(num, den), 6);
    if cards.length_unit_m == 1e-6 {
        Ok(text)
    } else if cards.length_unit_m == 1.0 {
        Ok(format!("{text}p"))
    } else {
        Err(format!(
            "unsupported length unit {} m",
            ledare_literals::float(cards.length_unit_m)
        ))
    }
}

/// Area and perimeter (nm², nm) of drain (`"d"`) and source (`"s"`) junctions.
pub type Junctions = [(&'static str, (i128, i128)); 2];

/// Validates optional flared ("dog-bone") source/drain geometry: either unset
/// or all-zero (no flare), or all four fields positive with `end_nm > neck_nm`
/// and `shared_nm > 2 * neck_nm`.
fn validated_flared(
    flared: Option<&FlaredSourceDrain>,
) -> Result<Option<(i128, i128, i128, i128)>, String> {
    let Some(f) = flared else {
        return Ok(None);
    };
    if f.width_nm == 0 && f.neck_nm == 0 && f.end_nm == 0 && f.shared_nm == 0 {
        return Ok(None);
    }
    let width = i128::from(f.width_nm);
    let neck = i128::from(f.neck_nm);
    let end = i128::from(f.end_nm);
    let shared = i128::from(f.shared_nm);
    if width <= 0 || neck <= 0 || end <= 0 || shared <= 0 {
        return Err(format!(
            "invalid flared_source_drain (width_nm={}, neck_nm={}, end_nm={}, shared_nm={}): \
             all four fields must be 0 or all four positive",
            f.width_nm, f.neck_nm, f.end_nm, f.shared_nm
        ));
    }
    if end <= neck {
        return Err(format!(
            "invalid flared_source_drain: end_nm ({}) must be greater than neck_nm ({})",
            f.end_nm, f.neck_nm
        ));
    }
    if shared <= 2 * neck {
        return Err(format!(
            "invalid flared_source_drain: shared_nm ({}) must be greater than 2 * neck_nm ({})",
            f.shared_nm,
            2 * neck
        ));
    }
    Ok(Some((width, neck, end, shared)))
}

/// Resolves optional flared source/drain geometry for `m.cell` from the PDK's
/// device classes.
fn flared_for<'a>(m: &Mosfet, pdk: &'a Process) -> Option<&'a FlaredSourceDrain> {
    if m.cell.is_empty() {
        return None;
    }
    pdk.device_classes
        .iter()
        .find(|c| c.nmos.cell == m.cell || c.pmos.cell == m.cell)
        .and_then(|c| c.flared_source_drain.as_option())
}

/// The area and perimeter (nm², nm) of the drain (`"d"`) and source (`"s"`)
/// diffusion of all of `m`'s fingers and multipliers in one row, returned in
/// Python dict insertion order: drain first, source second (`_source_drain`).
///
/// When `flared` is present and non-zero and `m.finger_width_nm < flared.width_nm`,
/// uses the default unbutted flared ("dog-bone") diffusion area and perimeter.
pub fn source_drain(
    m: &Mosfet,
    geometry: &SourceDrain,
    flared: Option<&FlaredSourceDrain>,
) -> Result<Junctions, String> {
    if geometry.end_nm == 0 {
        return Err("the PDK has no source and drain geometry".to_string());
    }
    let flared = validated_flared(flared)?;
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
    let calc = |inner: i128, ends: i128| match flared {
        Some((pad_w, neck, flared_end, flared_shared)) if width < pad_w => {
            let step = pad_w - width;
            let shared_area = flared_shared * pad_w - 2 * neck * step;
            let end_area = flared_end * pad_w - neck * step;
            (
                inner * shared_area + ends * end_area,
                2 * inner * (pad_w + flared_shared) + 2 * ends * (pad_w + flared_end),
            )
        }
        _ => (
            width * (shared * inner + end * ends),
            2 * inner * (width + shared) + 2 * ends * (width + end),
        ),
    };
    Ok([("d", calc(d_inner, d_ends)), ("s", calc(s_inner, s_ends))])
}

/// Formats a [`SourceValue`] as SPICE text (`_source_value`).
pub fn source_value(value: &SourceValue) -> String {
    let mut parts = vec![format!("DC {}", ledare_literals::float(value.dc))];
    if value.ac_magnitude != 0.0 {
        parts.push(format!(
            "AC {} {}",
            ledare_literals::float(value.ac_magnitude),
            ledare_literals::float(value.ac_phase_degrees),
        ));
    }
    match &value.transient {
        Some(source_value::Transient::Pulse(p)) => {
            let nums = [
                p.initial, p.pulsed, p.delay_s, p.rise_s, p.fall_s, p.width_s, p.period_s,
            ];
            let body = nums
                .into_iter()
                .map(ledare_literals::float)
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
                .map(ledare_literals::float)
                .collect::<Vec<_>>()
                .join(" ");
            parts.push(format!("SIN({body})"));
        }
        Some(source_value::Transient::Pwl(pwl)) => {
            let body = pwl
                .points
                .iter()
                .map(|pt| {
                    format!(
                        "{} {}",
                        ledare_literals::float(pt.time_s),
                        ledare_literals::float(pt.value)
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            parts.push(format!("PWL({body})"));
        }
        None => {}
    }
    parts.join(" ")
}

fn device_kind(device: &Device) -> Result<Kind, String> {
    devices::kind(device).ok_or_else(|| format!("device {} has no kind", quoted(&device.name)))
}

fn spice_prefix(kind: Kind) -> &'static str {
    match kind {
        Kind::Mosfet => "M",
        Kind::PdkResistor | Kind::PdkCapacitor => "X",
        Kind::PdkDiode => "D",
        Kind::IdealResistor => "R",
        Kind::IdealCapacitor => "C",
        Kind::IdealInductor => "L",
        // A source's card's letter, by which a deck alters it, saves its
        // current and sweeps it (`deck_words::source`).
        Kind::VoltageSource => deck_words::VOLTAGE,
        Kind::CurrentSource => deck_words::CURRENT,
        Kind::Vcvs => "E",
        Kind::Vccs => "G",
        Kind::Switch => "B",
    }
}

fn diode_spice<'a>(diode: &PdkDiode, pdk: Option<&'a Process>) -> Result<&'a DiodeSpice, String> {
    let pdk = pdk.ok_or_else(|| format!("diode {} needs a PDK", diode.cell))?;
    pdk.diode_classes
        .iter()
        .find(|c| c.cell == diode.cell)
        .map(|c| &*c.spice)
        .ok_or_else(|| format!("{} has no diode cell {}", pdk.name, diode.cell))
}

/// The SPICE name of a device, e.g. `"XMP"` for MOSFET `MP` in
/// SKY130. Matches [`Kind`] exhaustively.
pub fn spice_name(device: &Device, pdk: Option<&Process>) -> Result<String, String> {
    let kind = device_kind(device)?;
    let prefix = match kind {
        Kind::Mosfet => {
            let pdk = pdk.ok_or_else(|| format!("device {} needs a PDK", device.name))?;
            let subcircuit =
                pdk.cards.mosfet_form.as_known() == Some(card_format::MosfetForm::SUBCIRCUIT);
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
        | Kind::Vccs
        | Kind::Switch => spice_prefix(kind),
    };
    Ok(format!("{prefix}{}", device.name))
}

/// The SPICE line of MOSFET `m` as instance `name` on `nets` (`_mosfet_line`).
pub fn mosfet_line(
    name: &str,
    nets: &str,
    m: &Mosfet,
    pdk: &Process,
    one_finger: bool,
    scale: f64,
) -> Result<String, String> {
    let cards = &pdk.cards;
    let finger_width = i128::from(m.finger_width_nm);
    let m_fingers = i128::from(m.fingers);
    let m_mult = i128::from(m.multiplier);
    let (width, fingers, multiplier, share) = if one_finger {
        (finger_width, 1, 1, m_fingers * m_mult)
    } else if cards.fingers_as_devices {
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
        ledare_literals::float((multiplier as f64) * scale)
    };
    let mut line = format!(
        "{name} {nets} {} w={} l={} nf={fingers} m={count}",
        m.cell,
        length(width, cards)?,
        length(i128::from(m.length_nm), cards)?,
    );
    let flared = flared_for(m, pdk);
    for (terminal, (sd_area, sd_perimeter)) in source_drain(m, &pdk.source_drain, flared)? {
        let a = area(sd_area, share, cards)?;
        let p = length(round_half_to_even_i128(sd_perimeter, share), cards)?;
        line.push_str(&format!(" a{terminal}={a} p{terminal}={p}"));
    }
    if !cards.mosfet_parallel_param.is_empty() {
        line.push_str(&format!(" {}={multiplier}", cards.mosfet_parallel_param));
    }
    Ok(line)
}

/// MOSFET `device` written a finger at a time, shifted by `gradient`
/// (`_finger_lines`).
#[allow(clippy::too_many_arguments)]
pub fn finger_lines<'s>(
    device: &Device,
    net: &HashMap<String, String>,
    pdk: &Process,
    places: &[&Place],
    gradient: &Gradient,
    net_names: &mut Names,
    instance_names: &mut Names,
    mut mismatch: Option<&mut (dyn Sample + 's)>,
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
            .ok_or_else(|| format!("unknown net {}", quoted(k)))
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
            let idx =
                i32::try_from(index).map_err(|_| format!("finger index overflow: {index}"))?;
            line.push_str(&sample.params(&m.cell, identity, &[idx])?);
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
    cards: &CardFormat,
) -> Result<String, String> {
    let mut line = format!("{name} {nets} {cell}");
    if !spice.width.is_empty() {
        line.push_str(&format!(
            " {}={}",
            spice.width,
            length(i128::from(width_nm), cards)?
        ));
    }
    line.push_str(&format!(
        " {}={}",
        spice.length,
        length(i128::from(length_nm), cards)?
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
    pdk: Option<&Process>,
) -> Result<String, String> {
    let kind = device_kind(device)?;
    let name = spice_name(device, pdk)?;
    let terminals = devices::terminals(device).map_err(|e| e.to_string())?;
    let mut net_parts = Vec::with_capacity(terminals.len());
    for (_, terminal_net) in terminals {
        let mapped = net
            .get(terminal_net)
            .ok_or_else(|| format!("unknown net {}", quoted(terminal_net)))?;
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
                &pdk.cards,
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
                &pdk.cards,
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
                area(area_nm2, 1, &pdk.cards)?,
                spice.perimeter,
                length(perim_nm, &pdk.cards)?,
            ))
        }
        Kind::IdealResistor => {
            let device::Kind::IdealResistor(r) = value else {
                unreachable!()
            };
            Ok(format!("{name} {nets} {}", ledare_literals::float(r.ohms)))
        }
        Kind::IdealCapacitor => {
            let device::Kind::IdealCapacitor(c) = value else {
                unreachable!()
            };
            Ok(format!(
                "{name} {nets} {}",
                ledare_literals::float(c.farads)
            ))
        }
        Kind::IdealInductor => {
            let device::Kind::IdealInductor(l) = value else {
                unreachable!()
            };
            Ok(format!(
                "{name} {nets} {}",
                ledare_literals::float(l.henries)
            ))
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
            Ok(format!("{name} {nets} {}", ledare_literals::float(e.gain)))
        }
        Kind::Vccs => {
            let device::Kind::Vccs(g) = value else {
                unreachable!()
            };
            Ok(format!(
                "{name} {nets} {}",
                ledare_literals::float(g.siemens)
            ))
        }
        // Three cards, which its module writes in two places ([`module_lines`]).
        Kind::Switch => Err(format!(
            "switch {} is three cards, its own and its control's resistor and source, which \
             its module writes (switch_cards)",
            quoted(&device.name)
        )),
    }
}

/// The names of switch `device`'s control ([`switch_control`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchControl {
    /// The node that holds the control, `<device>#control`.
    pub node: String,
    /// The resistor of 1 ohm from the node to ground, `R<device>#control`.
    pub resistor: String,
    /// The voltage-controlled current source of 1 S that drives v(cp, cn)
    /// into the node, `G<device>#control`.
    pub source: String,
}

/// The node of switch `device`'s control and the cards of its resistor and
/// source: `<device>#control`, `R<device>#control` and `G<device>#control`,
/// of the separator of a card that Ledare writes inside a device
/// (`deck_words::internal`), which a deck's noise totals name as the kernel
/// runs them.
/// No net of a circuit holds a `#` (`names::is_net_name`), nor a device's
/// name, so none is ever a net's or a card's of the module; ngspice names
/// its own nodes inside a device so (`q1#base`), and a reader of a deck's
/// vectors that meets a `#` knows it for none of the fixture's
/// (ledare/view/spec/op.rs, `snapshot`).
pub fn switch_control(device: &str) -> SwitchControl {
    let node = deck_words::internal(device, "control");
    SwitchControl {
        resistor: format!("R{node}"),
        source: format!("G{node}"),
        node,
    }
}

/// The cards of switch `s`, written by [`switch_cards`]: its control's
/// resistor and source, which its module writes before its other cards,
/// every resistor first ([`module_lines`]), and its own card, which it
/// writes in the switch's place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchCards {
    /// `R<device>#control <device>#control 0 1.0 noisy=0`.
    pub resistor: String,
    /// `G<device>#control 0 <device>#control cp cn 1.0`.
    pub source: String,
    /// The behavioural current source of the law, `B<device> a b I = ...`.
    pub switch: String,
}

/// The cards of switch `device`, of the module whose nets `net` maps to
/// SPICE nodes ([`switch_cards`], [`switch_control`]).
fn switch_lines(
    device: &Device,
    net: &HashMap<String, String>,
    pdk: Option<&Process>,
) -> Result<SwitchCards, String> {
    let Some(device::Kind::Switch(s)) = &device.kind else {
        return Err(format!("device {} is not a switch", quoted(&device.name)));
    };
    let mut nodes = Vec::with_capacity(4);
    for (_, terminal_net) in devices::terminals(device).map_err(|e| e.to_string())? {
        nodes.push(
            net.get(terminal_net)
                .map(String::as_str)
                .ok_or_else(|| format!("unknown net {}", quoted(terminal_net)))?,
        );
    }
    let [a, b, cp, cn] = nodes[..] else {
        unreachable!("a switch has four terminals")
    };
    switch_cards(
        &device.name,
        &spice_name(device, pdk)?,
        s,
        [a, b, cp, cn],
        &switch_control(&device.name),
    )
}

/// The significant digits that ngspice keeps of each number of a `B` card:
/// it writes each again as `%18.10e` before it parses the card (inpcom.c,
/// `inp_modify_exp`).
const B_CARD_DIGITS: usize = 11;

/// `value` rounded to the digits that ngspice keeps of a `B` card's number,
/// so that the card states what ngspice holds, and a machine's last bit of
/// libm, whose `ln` a logarithm is, doesn't change a deck.
pub(crate) fn kept(value: f64) -> f64 {
    format!("{value:.*e}", B_CARD_DIGITS - 1)
        .parse()
        .expect("Rust reads back the number that it writes")
}

/// The significant digits of the threshold's first number; the second is
/// the rest of the literal's.
const THRESHOLD_DIGITS: usize = 10;

/// `threshold` in two numbers whose sum is its literal, as ngspice keeps
/// each to [`B_CARD_DIGITS`]: the literal's first [`THRESHOLD_DIGITS`]
/// significant digits, and the rest of them, 0 where it has no more.
pub(crate) fn split_threshold(threshold: f64) -> (f64, f64) {
    let written = ledare_literals::float(threshold);
    let (negative, unsigned) = match written.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, written.as_str()),
    };
    let (mantissa, exponent) = unsigned.split_once('e').unwrap_or((unsigned, "0"));
    let exponent: i32 = exponent.parse().expect("a literal's exponent is whole");
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all: String = format!("{whole}{fraction}");
    let leading = all.len() - all.trim_start_matches('0').len();
    let digits = all.trim_start_matches('0').trim_end_matches('0');
    if digits.is_empty() {
        return (0.0, 0.0);
    }
    // The first significant digit's power of ten.
    let first = i32::try_from(whole.len()).expect("a literal is short") - 1 + exponent
        - i32::try_from(leading).expect("a literal is short");
    let sign = if negative { "-" } else { "" };
    let number = |digits: &str, power: i32| -> f64 {
        let (head, tail) = digits.split_at(1);
        format!("{sign}{head}.{tail}e{power}")
            .parse()
            .expect("Rust reads a number of its digits")
    };
    let (high, low) = digits.split_at(digits.len().min(THRESHOLD_DIGITS));
    let low = low.trim_start_matches('0');
    if low.is_empty() {
        return (number(high, first), 0.0);
    }
    let power = first - i32::try_from(digits.len() - low.len()).expect("a literal is short");
    (number(high, first), number(low, power))
}

/// The last places of a switch's control by which its node may move from
/// one Newton iteration to the next, which its band holds its current
/// within an analysis's tolerance across: the accuracy's four.
const SWITCH_CONVERGED_PLACES: f64 = 4.0;

/// The least width of switch `s`'s band at which its current moves by at
/// most `reltol` of itself, the tolerance of ngspice's convergence test of
/// a behavioural source (`ASRCconvTest`), where its control's node moves by
/// four last places, so that Newton's iteration settles (ledare/toolbox/
/// ngspice/docs/decisions.md, "A switch is a behavioural current source of
/// its law, ..."). Its node holds a value of at most |threshold| + width/2
/// in its band, of which a last place is at most 2^-52 of it; ln G rises
/// across the band by ln(off/on) times 3 s^2 - 2 s^3, whose slope is at
/// most 1.5, so four places move ln G by at most
/// 6 ln(off/on) 2^-52 (|threshold| + width/2) / width, which is at most
/// `reltol` where the width is at least
/// 6 ln(off/on) 2^-52 |threshold| / (reltol - 3 ln(off/on) 2^-52): of the
/// switch's own ln(off/on), as the test is of its own current.
pub fn switch_least_width(s: &Switch, reltol: f64) -> f64 {
    let places = SWITCH_CONVERGED_PLACES * f64::EPSILON * 1.5 * (s.off / s.on).ln();
    places * s.threshold.abs() / (reltol - places / 2.0)
}

/// The refusal of switch `s`, `device` of `module`, whose band is
/// narrower than [`switch_least_width`] of `reltol`, the tightest tolerance
/// of a deck's analyses and of its operating point's capture. A switch whose
/// values are outside their bounds (ledare/circuit/validate.rs,
/// `switch_problems`) is refused for them first, as its least width is no
/// figure of them: an `on` of 0 would make it NaN.
pub fn switch_band(module: &str, device: &str, s: &Switch, reltol: f64) -> Result<(), String> {
    let problems =
        circuit::validate::switch_problems(&format!("{module}: switch {}", quoted(device)), s);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let least = switch_least_width(s, reltol);
    if s.width >= least {
        return Ok(());
    }
    Err(format!(
        "{module}: switch {}: its band of {} V is narrower than the {} V that an operating \
         point solved to reltol {} needs of its off and on at a threshold of {} V: its current \
         would move by more than that tolerance with four last places of its control, so that \
         Newton's iteration may not settle",
        quoted(device),
        ledare_literals::float(s.width),
        ledare_literals::float(least),
        ledare_literals::float(reltol),
        ledare_literals::float(s.threshold),
    ))
}

/// Whether a module of `package` holds a switch, whose deck's capture of
/// its operating point writes its vectors plainly (deck.rs, `captured`).
pub fn has_switch(package: &Package) -> bool {
    package.modules.iter().any(|module| {
        matches!(&module.body, Some(module::Body::Netlist(netlist))
            if netlist
                .devices
                .iter()
                .any(|d| matches!(d.kind, Some(device::Kind::Switch(_)))))
    })
}

/// Refuses each switch of `package` whose band is narrower than
/// [`switch_least_width`] of `reltol` ([`switch_band`]).
pub fn switch_bands(package: &Package, reltol: f64) -> Result<(), String> {
    for module in &package.modules {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        for device in &netlist.devices {
            if let Some(device::Kind::Switch(s)) = &device.kind {
                switch_band(&module.name, &device.name, s, reltol)?;
            }
        }
    }
    Ok(())
}

/// The names that pinned ngspice 47's `save` reads, in any case, as words of
/// its own where a deck saves a net of that name, `save v(<net>)`, each with
/// what it reads it as (ledare/toolbox/ngspice/docs/decisions.md, "A deck
/// saves no net of a name that ngspice's `save` reads as a word of its
/// own, ..."): `save` strips `v(...)` (breakp2.c, `copynode`), and each of
/// these, compared in any case, is a keyword of the plot's saves (outitf.c,
/// `beginPlot`).
pub const UNSAVED_NETS: [(&str, &str); 5] = [
    (
        "all",
        "saves every vector of the circuit, its devices' internal nodes among them",
    ),
    (
        "allv",
        "saves every vector of the circuit, its devices' internal nodes among them",
    ),
    (
        "alli",
        "requests the terminal currents that ngspice derives from the internal nodes of the devices it recognises, and not the net's voltage",
    ),
    (
        "nosub",
        "saves every vector of the circuit but its subcircuits' nodes",
    ),
    (
        "nointernals",
        "saves every vector of the circuit but its devices' internal nodes",
    ),
];

/// Refuses each of `vectors`, those that a deck of the testbench `module`
/// saves, that is the voltage of a node whose whole spelling, as the deck
/// saves it, is one of [`UNSAVED_NETS`] in any case, as ngspice compares
/// them, naming the net and the module. The deck saves a node by its path
/// from the testbench's top, after the netlister flattens its instances'
/// names (`v(xdut.all)`), so that such a spelling is a net of the top
/// module's alone: a net `all` inside an instance, a module of nets or of
/// cards, is saved by its path, which ngspice reads as a node's.
pub fn saved_nets<'a>(
    module: &str,
    vectors: impl IntoIterator<Item = &'a String>,
) -> Result<(), String> {
    let open = deck_words::voltage("");
    let open = open.strip_suffix(deck_words::CLOSE).unwrap_or(&open);
    for vector in vectors {
        let Some(net) = vector
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(deck_words::CLOSE))
        else {
            continue;
        };
        if let Some((_, reading)) = UNSAVED_NETS
            .iter()
            .find(|(word, _)| word.eq_ignore_ascii_case(net))
        {
            return Err(format!(
                "{module}: net {}: ngspice can't save a net of that name, which its `save` \
                 reads as other than the net's: `save v({net})` {reading}; rename it",
                quoted(net),
            ));
        }
    }
    Ok(())
}

/// ` - x` of `x` at least 0 and ` + -x` of a negative one, as a `B` card
/// subtracts it: no sign follows an operator.
fn minus(x: f64) -> String {
    if x < 0.0 {
        format!(" + {}", ledare_literals::float(-x))
    } else {
        format!(" - {}", ledare_literals::float(x.abs()))
    }
}

/// The cards of switch `s`, `device`, written as `name` on its nets
/// `[a, b, cp, cn]` (ledare/toolbox/ngspice/docs/decisions.md, "A switch is
/// a behavioural current source of its law, ..."): its control's resistor,
/// a noiseless 1 ohm from the node `control.node` to ground, and its
/// control's source, a voltage-controlled current source of 1 S that drives
/// v(cp, cn) into that node, so that the node holds v(cp, cn); and the
/// switch, a behavioural current source of circuit.proto's law that reads
/// its control there alone, its conductance from `a` to `b`
///
/// `exp(-ln(off) + (ln(off) - ln(on)) * s * s * (3 - 2 * s))`,
///
/// `s` the control's place in its band, from its centre, clamped to 0 and
/// 1: `min(max(0.5 + (v(control) - high - low) / width, 0), 1)`, the
/// threshold in two numbers ([`split_threshold`]), each logarithm a number
/// of its own ([`kept`]). Refused, naming the device, where its values are
/// outside their bounds (ledare/circuit/validate.rs, `switch_problems`),
/// which the deck compiler doesn't otherwise check; a deck refuses a band
/// too narrow for its analyses' tolerance ([`switch_bands`]). Its module
/// writes the resistor and the source before every other card of its own
/// ([`module_lines`]).
pub fn switch_cards(
    device: &str,
    name: &str,
    s: &Switch,
    nets: [&str; 4],
    control: &SwitchControl,
) -> Result<SwitchCards, String> {
    let place = format!("switch {}", quoted(device));
    let problems = circuit::validate::switch_problems(&place, s);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let [a, b, cp, cn] = nets;
    let (high, low) = split_threshold(s.threshold);
    let mut offset = String::new();
    for part in [high, low] {
        if part != 0.0 {
            offset.push_str(&minus(part));
        }
    }
    let node = &control.node;
    let place = if offset.is_empty() {
        format!("v({node})")
    } else {
        format!("(v({node}){offset})")
    };
    let place = format!(
        "min(max(0.5 + {place} / {}, 0), 1)",
        ledare_literals::float(s.width)
    );
    let (ln_off, ln_on) = (kept(s.off.ln()), kept(s.on.ln()));
    let one = ledare_literals::float(1.0);
    Ok(SwitchCards {
        resistor: format!("{} {node} 0 {one} noisy=0", control.resistor),
        source: format!("{} 0 {node} {cp} {cn} {one}", control.source),
        switch: format!(
            "{name} {a} {b} I = v({a},{b}) * exp({} + ({}{}) * {place} * {place} * (3 - 2 * {place}))",
            ledare_literals::float(0.0 - ln_off),
            ledare_literals::float(ln_off),
            minus(ln_on),
        ),
    })
}

/// The cell of `device` and its number of units for Monte Carlo mismatch
/// dealing. Matches [`Kind`] exhaustively.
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
        | Kind::Vccs
        | Kind::Switch => Ok(None),
    }
}

pub(crate) fn check_case_insensitive<'a>(
    where_: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<(), String> {
    let mut seen: HashMap<String, &'a str> = HashMap::new();
    for name in names {
        let other = *seen.entry(name.to_ascii_lowercase()).or_insert(name);
        if other != name {
            return Err(format!(
                "{where_}: {} and {} differ only in case, which SPICE does not distinguish",
                quoted(other),
                quoted(name),
            ));
        }
    }
    Ok(())
}

/// The SPICE subcircuit of each module, by module name (`subckt_names`): its
/// name, a module of cards' as a netlist's.
pub fn subckt_names(package: &Package) -> Result<HashMap<String, String>, String> {
    let mut order: Vec<&str> = Vec::with_capacity(package.modules.len());
    let mut subckts: HashMap<String, String> = HashMap::with_capacity(package.modules.len());
    for m in &package.modules {
        let subckt = m.name.as_str();
        if !subckts.contains_key(&m.name) {
            order.push(m.name.as_str());
        }
        subckts.insert(m.name.clone(), subckt.to_string());
    }
    let mut seen: HashMap<String, &str> = HashMap::new();
    for module_name in order {
        let subckt = &subckts[module_name];
        let other = *seen
            .entry(subckt.to_ascii_lowercase())
            .or_insert(module_name);
        if other != module_name {
            return Err(format!(
                "modules {other} and {module_name} are both subcircuit {}, or \
                 differ only in case, which SPICE does not distinguish",
                quoted(subckt),
            ));
        }
    }
    Ok(subckts)
}

/// Checks that ngspice reads `subckt` as written (`_check_subckt`).
pub fn check_subckt(module: &str, subckt: &str) -> Result<(), String> {
    if let Some(reserved) = magic_netlist::reserved_subcircuit(subckt) {
        return Err(format!(
            "{module}: its subcircuit is named {}, {reserved}; rename it",
            quoted(subckt),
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
            calls.insert(first.to_ascii_lowercase(), first);
        }
    }
    for name in nets {
        if name.eq_ignore_ascii_case("temper") {
            return Err(format!(
                "{module}: ngspice crashes on a net named {}, which it reads \
                 as an expression's temperature; rename it",
                quoted(name),
            ));
        }
        if let Some((first, _)) = name.split_once('.')
            && let Some(call) = calls.get(&first.to_ascii_lowercase())
        {
            return Err(format!(
                "{module}: the net {} is named as a node inside {call}, \
                 which ngspice would join it to; rename it",
                quoted(name),
            ));
        }
    }
    Ok(())
}

/// Default capacity of [`SpiceCache`]: how many modules of cards a batch
/// keeps written.
pub const DEFAULT_CACHE_CAPACITY: usize = 16;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

struct CacheEntry {
    module_hash: u64,
    module: Vec<u8>,
    vocab: Vocabulary,
    written: Arc<Body>,
}

/// Bounded per-batch LRU cache of the written cards of modules of cards
/// ([`body::Body`]), keyed on the module's encoding and the PDK's
/// vocabulary, so that a batch of a block's sessions checks and writes its
/// extracted cards once.
pub struct SpiceCache {
    capacity: usize,
    entries: VecDeque<CacheEntry>,
    hits: usize,
    misses: usize,
}

impl Default for SpiceCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SpiceCache {
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CACHE_CAPACITY)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            entries: VecDeque::with_capacity(capacity),
            hits: 0,
            misses: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn misses(&self) -> usize {
        self.misses
    }

    /// The cards of `module`, a module of cards, as the netlister writes
    /// them, checked against `pdk`'s vocabulary ([`body::body`]), of the
    /// cache where it holds them. Refusals are never cached.
    pub fn body(&mut self, module: &Module, pdk: Option<&Process>) -> Result<Arc<Body>, String> {
        let vocab = body::vocabulary(pdk)?;
        let encoded = module.encode_to_vec();
        let module_hash = fnv1a(&encoded);
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.module_hash == module_hash && e.module == encoded && e.vocab == vocab)
        {
            self.hits += 1;
            let entry = self.entries.remove(pos).expect("position in bounds");
            let found = Arc::clone(&entry.written);
            self.entries.push_back(entry);
            return Ok(found);
        }
        self.misses += 1;
        let written = Arc::new(written(module, &vocab)?);
        if self.capacity > 0 {
            self.entries.push_back(CacheEntry {
                module_hash,
                module: encoded,
                vocab,
                written: Arc::clone(&written),
            });
            while self.entries.len() > self.capacity {
                self.entries.pop_front();
            }
        }
        Ok(written)
    }
}

/// The written cards of `module` with `vocab`, refused where it isn't a
/// module of cards.
fn written(module: &Module, vocab: &Vocabulary) -> Result<Body, String> {
    let Some(cards) = circuit_cards::body(module) else {
        return Err(format!("{} isn't a module of cards", module.name));
    };
    body::body(module, cards, vocab)
}

/// The cards of `module`, a module of cards, as the netlister writes them,
/// checked against `pdk`'s vocabulary, of `cache` where it is given.
pub fn body_of(
    module: &Module,
    pdk: Option<&Process>,
    cache: Option<&mut SpiceCache>,
) -> Result<Arc<Body>, String> {
    if let Some(cache) = cache {
        return cache.body(module, pdk);
    }
    Ok(Arc::new(written(module, &body::vocabulary(pdk)?)?))
}

/// Shifts each finger card of a module of cards, `body`, by `gradient`.
pub fn shift_cards(
    module: &str,
    body: &Body,
    cards: &mut [Vec<String>],
    after: &mut HashMap<usize, Vec<String>>,
    fingers: &[Place],
    gradient: &Gradient,
) -> Result<(), String> {
    let mut by_instance: HashMap<&str, &Place> =
        fingers.iter().map(|p| (p.instance.as_str(), p)).collect();
    let used = || {
        std::iter::once(body.subckt.as_str())
            .chain(body.pins.iter().map(String::as_str))
            .chain(
                body.cards()
                    .flat_map(|c| c.words.iter().map(String::as_str)),
            )
    };
    let mut net_names = Names::new(used());
    let mut instance_names = Names::new(used());
    for (index, card) in body.cards().enumerate() {
        let Some(name) = card.name() else {
            continue;
        };
        let Some(place) = by_instance.remove(name) else {
            continue;
        };
        let nodes = card.nodes();
        if !name.starts_with('X') || nodes.len() != 4 {
            return Err(format!("{module}: {name} is no MOSFET's instance"));
        }
        let shifted = shifted_with_names(
            gradient,
            place,
            name,
            [nodes[0], nodes[1], nodes[2], nodes[3]],
            &mut net_names,
            &mut instance_names,
        );
        let mut new_words = Vec::with_capacity(cards[index].len() + 1);
        new_words.push(name.to_string());
        new_words.extend(shifted.nodes);
        if cards[index].len() > 5 {
            new_words.extend_from_slice(&cards[index][5..]);
        }
        if shifted.scale != 1.0 {
            new_words.push(format!("m={}", ledare_literals::float(shifted.scale)));
        }
        cards[index] = new_words;
        after.insert(index, shifted.lines);
    }
    if !by_instance.is_empty() {
        let mut missing: Vec<&str> = by_instance.keys().copied().collect();
        missing.sort_unstable();
        return Err(format!(
            "{module} has no device {}, which have places",
            missing.join(", "),
        ));
    }
    Ok(())
}

/// Optional per-module context for [`module_lines`].
#[derive(Default)]
pub struct ModuleLinesContext<'a> {
    pub fingers: Option<&'a [Place]>,
    pub gradient: Option<&'a Gradient>,
    pub mismatch: Option<&'a mut dyn Sample>,
    pub path: &'a str,
    pub stress_scale: Option<f64>,
    pub stressed: Option<&'a mut Vec<Stressed>>,
    pub counted: Option<&'a mut HashMap<String, Mosfets>>,
    pub cache: Option<&'a mut SpiceCache>,
}

/// The SPICE lines of `module`.
pub fn module_lines(
    module: &Module,
    pdk: Option<&Process>,
    ports: &HashMap<String, Vec<String>>,
    subckts: &HashMap<String, String>,
    top: bool,
    ctx: &mut ModuleLinesContext<'_>,
) -> Result<Vec<String>, String> {
    let prefix = if ctx.path.is_empty() {
        String::new()
    } else {
        format!("{}/", ctx.path)
    };
    if let Some(module::Body::Cards(_)) = &module.body {
        if top {
            return Err("the top module cannot be a module of cards".to_string());
        }
        check_subckt(&module.name, &module.name)?;
        let written = body_of(module, pdk, ctx.cache.as_deref_mut())?;
        let mut cards: Vec<Vec<String>> = written.cards().map(|c| c.words.clone()).collect();
        let mut after: HashMap<usize, Vec<String>> = HashMap::new();
        stress::apply_stress(
            &module.name,
            &written,
            &mut cards,
            pdk,
            ctx.stress_scale,
            ctx.stressed.as_deref_mut(),
        )?;
        if let Some(counted) = ctx.counted.as_deref_mut() {
            counted.insert(module.name.clone(), stress::count_mosfets(&written, pdk)?);
        }
        if let (Some(fingers), Some(gradient)) = (ctx.fingers, ctx.gradient) {
            shift_cards(
                &module.name,
                &written,
                &mut cards,
                &mut after,
                fingers,
                gradient,
            )?;
        }
        if let Some(mismatch) = ctx.mismatch.as_deref_mut() {
            mismatch.deal(&module.name, &written, &mut cards, &prefix)?;
        }
        let raw = written.lines(Some(&cards));
        let (header, rest) = raw.split_first().expect("lines has a header");
        let (ends, body) = rest.split_last().expect("lines has .ends");
        let mut out = Vec::with_capacity(raw.len() + after.values().map(Vec::len).sum::<usize>());
        out.push(header.clone());
        for (index, card_line) in body.iter().enumerate() {
            out.push(card_line.clone());
            if let Some(extra) = after.get(&index) {
                out.extend(extra.iter().cloned());
            }
        }
        out.push(ends.clone());
        return Ok(out);
    }

    let empty_netlist = Netlist::default();
    let netlist = match &module.body {
        Some(module::Body::Netlist(n)) => n,
        _ => &empty_netlist,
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
    let mut net: HashMap<String, String> = netlist
        .nets
        .iter()
        .map(|n| (n.clone(), n.clone()))
        .collect();
    let grounds: Vec<&str> = module
        .ports
        .iter()
        .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
        .map(|p| p.name.as_str())
        .collect();
    for name in &netlist.nets {
        let lower = name.to_ascii_lowercase();
        if (lower == "gnd" || lower == "0") && !(top && grounds.contains(&name.as_str())) {
            return Err(format!(
                "{}: SPICE treats a net named {} as global ground; rename it (e.g. vss)",
                module.name,
                quoted(name),
            ));
        }
    }
    let mut lines = Vec::new();
    if top {
        if module.kind.as_known() != Some(module::Kind::TESTBENCH) {
            return Err(format!("top module {} is not a testbench", module.name));
        }
        if grounds.len() != 1 {
            return Err(format!(
                "testbench {} must have one GROUND port",
                module.name
            ));
        }
        net.insert(grounds[0].to_string(), "0".to_string());
        lines.push(format!("* testbench {}", module.name));
    } else {
        check_subckt(&module.name, &module.name)?;
        let port_list = module
            .ports
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(format!(".subckt {} {port_list}", module.name));
    }
    for instance in &netlist.instances {
        let connections: HashMap<&str, &str> = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        let mod_ports = ports
            .get(&instance.module)
            .ok_or_else(|| format!("unknown module {}", quoted(&instance.module)))?;
        let subckt = subckts
            .get(&instance.module)
            .ok_or_else(|| format!("unknown subcircuit for module {}", quoted(&instance.module)))?;
        let mut conn_nets = Vec::with_capacity(mod_ports.len());
        for port_name in mod_ports {
            let wire = connections.get(port_name.as_str()).ok_or_else(|| {
                format!(
                    "instance {} missing connection for port {}",
                    instance.name,
                    quoted(port_name)
                )
            })?;
            let mapped = net
                .get(*wire)
                .ok_or_else(|| format!("unknown net {}", quoted(wire)))?;
            conn_nets.push(mapped.as_str());
        }
        lines.push(format!(
            "{} {} {subckt}",
            deck_words::instance_card(&instance.name),
            conn_nets.join(" ")
        ));
    }
    let mut by_device: HashMap<&str, Vec<&Place>> = HashMap::new();
    for place in ctx.fingers.unwrap_or(&[]) {
        by_device
            .entry(place.device.as_str())
            .or_default()
            .push(place);
    }
    let mut net_names = Names::new(net.values().map(String::as_str));
    let mut used_instances = Vec::with_capacity(netlist.instances.len() + netlist.devices.len());
    for i in &netlist.instances {
        used_instances.push(deck_words::instance_card(&i.name));
    }
    for d in &netlist.devices {
        used_instances.push(spice_name(d, pdk)?);
    }
    let mut instance_names = Names::new(used_instances.iter().map(String::as_str));
    let mut mosfets = 0usize;
    // Each switch's control's resistor and source, which the module writes
    // before every other card of its own, every resistor first.
    let mut control_resistors = Vec::new();
    let mut control_sources = Vec::new();
    for device in &netlist.devices {
        let identity = format!("{prefix}{}", device.name);
        let is_mosfet = matches!(device.kind, Some(device::Kind::Mosfet(_)));
        if let (Some(_), Some(gradient)) = (ctx.fingers, ctx.gradient)
            && is_mosfet
        {
            let pdk = pdk.ok_or_else(|| format!("device {} needs a PDK", device.name))?;
            let places = by_device.remove(device.name.as_str()).unwrap_or_default();
            mosfets += places.len();
            lines.extend(finger_lines(
                device,
                &net,
                pdk,
                &places,
                gradient,
                &mut net_names,
                &mut instance_names,
                ctx.mismatch.as_deref_mut(),
                &identity,
            )?);
            continue;
        }
        if is_mosfet {
            mosfets += 1;
        }
        // A switch has no units, so no mismatch.
        if matches!(device.kind, Some(device::Kind::Switch(_))) {
            let cards = switch_lines(device, &net, pdk)?;
            control_resistors.push(cards.resistor);
            control_sources.push(cards.source);
            lines.push(cards.switch);
            continue;
        }
        let mut line = device_line(device, &net, pdk)?;
        if let (Some(mismatch), Some((cell, count))) =
            (ctx.mismatch.as_deref_mut(), device_units(device)?)
        {
            let count_i32 =
                i32::try_from(count).map_err(|_| format!("unit count overflow: {count}"))?;
            let indices: Vec<i32> = (0..count_i32).collect();
            line.push_str(&mismatch.params(&cell, &identity, &indices)?);
        }
        lines.push(line);
    }
    // After the module's first line, its `* testbench` comment or its
    // `.subckt` card, so that ngspice numbers each control's node before the
    // module's other nodes that no earlier card named, and the nodes that the
    // controls read next: a measured mitigation of KLU's choice of a
    // transient's pivots, which the switch's control otherwise drew into the
    // circuit's own (ledare/toolbox/ngspice/docs/decisions.md, "A switch is a
    // behavioural current source of its law, ...").
    lines.splice(1..1, control_resistors.into_iter().chain(control_sources));
    if !by_device.is_empty() {
        let mut missing: Vec<&str> = by_device.keys().copied().collect();
        missing.sort_unstable();
        return Err(format!(
            "{} has no MOSFET {}, which have places",
            module.name,
            missing.join(", "),
        ));
    }
    check_nets(
        &module.name,
        netlist.nets.iter().map(|n| net[n].as_str()),
        &lines,
    )?;
    if let Some(counted) = ctx.counted.as_deref_mut() {
        counted.insert(
            module.name.clone(),
            Mosfets {
                instances: mosfets,
                fingers: 0,
            },
        );
    }
    if !top {
        lines.push(format!(".ends {}", module.name));
    }
    Ok(lines)
}

/// The SPICE text of every module of a package as a
/// subcircuit.
pub fn subcircuits(
    package: &Package,
    pdk: &Process,
    mut cache: Option<&mut SpiceCache>,
) -> Result<String, String> {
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
        let mut ctx = ModuleLinesContext {
            cache: cache.as_deref_mut(),
            ..Default::default()
        };
        lines.extend(module_lines(
            module,
            Some(pdk),
            &ports,
            &subckts,
            false,
            &mut ctx,
        )?);
        lines.push(String::new());
    }
    Ok(lines.join("\n"))
}
