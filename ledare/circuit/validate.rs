// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks the rules of circuit.proto that the schema itself cannot
//! express: validate.py's `problems` and `validate`, and its private
//! checks, each with its Python's name without its leading `_`, writing
//! each problem in the Python's words (proposals/done/procedural_schematics.md,
//! "Errors in Rust").
//!
//! The problems come in the Python's order, which follows its dicts' and
//! lists' orders: where a dict's order reaches a problem (a matched group's
//! kinds and units, a module's unanswered complements), a `Vec` of its keys
//! in the order of their first insertion keeps it; the Python reads a set
//! only by membership, and the dicts that it sorts first (the dummy
//! switches stated twice) are `BTreeMap`s. The instantiation cycles, which
//! the Python finds by recursion, are found on a stack of the search's own,
//! taken in the Python's order, so that no depth of calls follows from the
//! depth of the hierarchy.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use circuit_rust_proto::ledare::{
    Device, DifferentialPair, DummySwitch, MatchGroup, Module, Mosfet, Netlist, Package, Polarity,
    Switch, device, intent, module, port,
};
use ledare_literals::quoted;

use crate::Unsupported;
use crate::devices::{self, Kind};
use crate::intents::{self, Classification};
use crate::modules::{self, Modules};
use crate::{electrical, floating, names, symmetry};

/// A circuit that breaks one or more rules, `CircuitError`: its problems,
/// all of them, in the order found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CircuitError {
    /// Each rule that the circuit breaks, in validation's words.
    pub problems: Vec<String>,
}

impl fmt::Display for CircuitError {
    /// "invalid circuit:" and each problem on a line of its own after two
    /// spaces, as the Python's `str` of it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid circuit:\n  {}", self.problems.join("\n  "))
    }
}

impl std::error::Error for CircuitError {}

/// How [`validate`] fails: the package breaks rules, or it is one that no
/// caller gives, on which [`problems`] fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `CircuitError`: the rules that the package breaks.
    Circuit(CircuitError),
    /// An input that no caller gives ([`problems`]).
    Unsupported(Unsupported),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Circuit(error) => write!(f, "{error}"),
            Failure::Unsupported(unsupported) => write!(f, "{unsupported}"),
        }
    }
}

impl std::error::Error for Failure {}

impl From<Unsupported> for Failure {
    fn from(unsupported: Unsupported) -> Failure {
        Failure::Unsupported(unsupported)
    }
}

/// Each of `names` that comes more than once, in the order of its second
/// coming, once: `_duplicates`.
fn duplicates<'n>(names: impl IntoIterator<Item = &'n str>) -> Vec<&'n str> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for name in names {
        if seen.contains(name) && !found.contains(&name) {
            found.push(name);
        }
        seen.insert(name);
    }
    found
}

/// Each of `names` that differs from an earlier one only in ASCII case,
/// once, after the first of its spellings, `_case_clashes`: SPICE reads the
/// two as one. Names are ASCII, and one that isn't is refused as invalid
/// all the same.
fn case_clashes<'n>(names: impl IntoIterator<Item = &'n str>) -> Vec<(&'n str, &'n str)> {
    let mut first: HashMap<String, &'n str> = HashMap::new();
    let mut clashing: HashSet<&'n str> = HashSet::new();
    let mut clashes: Vec<(&'n str, &'n str)> = Vec::new();
    for name in names {
        let earlier = *first.entry(name.to_ascii_lowercase()).or_insert(name);
        if earlier != name && clashing.insert(name) {
            clashes.push((earlier, name));
        }
    }
    clashes
}

/// `net`'s first name, before its first `.`, where it is one that Magic's
/// extraction gives a device, `X` and a number as Magic prints it, without
/// a leading zero, in any case, as `x2` and `X1.y` begin, and not `x01`:
/// `_extracted_device_name`. The extraction names a net's
/// nodes `<net>.t0`, `<net>.n1`, which ngspice reads as nodes inside the
/// device of that name (decisions/schematics.md, "A manufacturable module's
/// net doesn't begin with a name that the extraction gives a device").
pub fn extracted_device_name(net: &str) -> Option<&str> {
    let first = net.split('.').next().unwrap_or_default();
    let mut chars = first.chars();
    let x = chars.next().is_some_and(|c| c.eq_ignore_ascii_case(&'x'));
    let digits = chars.as_str();
    let number = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));
    (x && number).then_some(first)
}

/// A problem of each of `values`, a device's sizes by their fields, that
/// isn't positive: `_check_geometry`.
fn check_geometry(place: &str, values: &[(&str, i64)], problems: &mut Vec<String>) {
    for (field, value) in values {
        if *value <= 0 {
            problems.push(format!("{place}: {field} must be positive, got {value}"));
        }
    }
}

/// The bounds of a switch's values (circuit.proto's `Switch`): its
/// resistances in ohms, its threshold's distance from 0 and its width in
/// volts, and its width at least this fraction of its threshold's
/// magnitude: conservative bounds, past which ngspice's deck of a switch was
/// measured to go wrong (decisions/netlists_and_simulation.md, "A switch's
/// law and its values' bounds are the circuit's, ..."): validate.py's
/// `_SWITCH_...`.
const SWITCH_LEAST_OHMS: f64 = 1e-6;
const SWITCH_MOST_OHMS: f64 = 1e15;
const SWITCH_MOST_THRESHOLD: f64 = 1e6;
const SWITCH_LEAST_WIDTH: f64 = 1e-9;
const SWITCH_MOST_WIDTH: f64 = 1e6;
const SWITCH_LEAST_RELATIVE_WIDTH: f64 = 1e-9;

/// The problems of a switch's values, at `place`: one that isn't finite,
/// and then each bound that a finite one breaks: `_check_switch`.
fn check_switch(place: &str, switch: &Switch, problems: &mut Vec<String>) {
    let values = [
        ("on resistance", switch.on),
        ("off resistance", switch.off),
        ("threshold", switch.threshold),
        ("width", switch.width),
    ];
    let mut infinite = false;
    for (name, value) in values {
        if !value.is_finite() {
            infinite = true;
            problems.push(format!(
                "{place}: {name} must be finite, got {}",
                ledare_literals::float(value)
            ));
        }
    }
    if infinite {
        return;
    }
    for (name, value) in [("on resistance", switch.on), ("off resistance", switch.off)] {
        if !(SWITCH_LEAST_OHMS..=SWITCH_MOST_OHMS).contains(&value) {
            problems.push(format!(
                "{place}: {name} must be from 1e-6 ohm to 1e15 ohm, got {}",
                ledare_literals::float(value)
            ));
        }
    }
    if switch.off < 2.0 * switch.on {
        problems.push(format!(
            "{place}: off resistance must be at least twice the on resistance, got {} and {}",
            ledare_literals::float(switch.off),
            ledare_literals::float(switch.on)
        ));
    }
    if switch.threshold.abs() > SWITCH_MOST_THRESHOLD {
        problems.push(format!(
            "{place}: threshold must be within 1e6 V of 0, got {}",
            ledare_literals::float(switch.threshold)
        ));
    }
    if !(SWITCH_LEAST_WIDTH..=SWITCH_MOST_WIDTH).contains(&switch.width) {
        problems.push(format!(
            "{place}: width must be from 1e-9 V to 1e6 V, got {}",
            ledare_literals::float(switch.width)
        ));
    }
    if switch.width < SWITCH_LEAST_RELATIVE_WIDTH * switch.threshold.abs() {
        problems.push(format!(
            "{place}: width must be at least 1e-9 of the threshold's magnitude, got {} for a \
             threshold of {}",
            ledare_literals::float(switch.width),
            ledare_literals::float(switch.threshold)
        ));
    }
}

/// The problems of `switch`'s values, at `place`, as [`check_switch`] finds
/// them, in [`problems`]' words: of a testbench that a bench's fixture
/// builds, which the runner holds to validate.py's rules where it builds it
/// (ledare/spec/runner, `testbench::problems`), and of a switch that a
/// simulator's deck compilation writes, which refuses one outside its
/// bounds without validating the rest of its circuit
/// (ledare/toolbox/ngspice/compile/spice_writer.rs).
pub fn switch_problems(place: &str, switch: &Switch) -> Vec<String> {
    let mut problems = Vec::new();
    check_switch(place, switch, &mut problems);
    problems
}

/// The problems of a device of `kind`, at `place`: a MOSFET's unspecified
/// polarity, a PDK device's empty cell and sizes that aren't positive, an
/// ideal element's value, a source's piecewise linear times that are none
/// or out of order, and a switch's values outside their bounds:
/// `_check_device`.
fn check_device(place: &str, kind: &device::Kind, problems: &mut Vec<String>) {
    let cell = |value: &str, problems: &mut Vec<String>| {
        if value.is_empty() {
            problems.push(format!("{place}: cell is empty"));
        }
    };
    match kind {
        device::Kind::Mosfet(m) => {
            if m.polarity == Polarity::POLARITY_UNSPECIFIED {
                problems.push(format!("{place}: polarity is unspecified"));
            }
            cell(&m.cell, problems);
            check_geometry(
                place,
                &[
                    ("finger_width_nm", m.finger_width_nm),
                    ("length_nm", m.length_nm),
                    ("fingers", i64::from(m.fingers)),
                    ("multiplier", i64::from(m.multiplier)),
                ],
                problems,
            );
        }
        device::Kind::PdkResistor(r) => {
            cell(&r.cell, problems);
            check_geometry(
                place,
                &[
                    ("width_nm", r.width_nm),
                    ("length_nm", r.length_nm),
                    ("multiplier", i64::from(r.multiplier)),
                ],
                problems,
            );
        }
        device::Kind::PdkCapacitor(c) => {
            cell(&c.cell, problems);
            check_geometry(
                place,
                &[
                    ("width_nm", c.width_nm),
                    ("length_nm", c.length_nm),
                    ("multiplier", i64::from(c.multiplier)),
                ],
                problems,
            );
        }
        device::Kind::PdkDiode(d) => {
            cell(&d.cell, problems);
            check_geometry(
                place,
                &[("width_nm", d.width_nm), ("length_nm", d.length_nm)],
                problems,
            );
        }
        // A NaN is no problem of any, as Python's comparisons of it are
        // false too.
        device::Kind::IdealResistor(r) => {
            if r.ohms <= 0.0 {
                problems.push(format!("{place}: resistance must be positive"));
            }
        }
        device::Kind::IdealCapacitor(c) => {
            if c.farads < 0.0 {
                problems.push(format!("{place}: capacitance must not be negative"));
            }
        }
        device::Kind::IdealInductor(l) => {
            if l.henries <= 0.0 {
                problems.push(format!("{place}: inductance must be positive"));
            }
        }
        device::Kind::VoltageSource(v) => check_pwl(place, &v.value, problems),
        device::Kind::CurrentSource(i) => check_pwl(place, &i.value, problems),
        device::Kind::Vcvs(_) | device::Kind::Vccs(_) => {}
        device::Kind::Switch(switch) => check_switch(place, switch, problems),
    }
}

/// The problem of a source's value whose transient is piecewise linear,
/// of times that are none or out of order.
fn check_pwl(
    place: &str,
    value: &circuit_rust_proto::ledare::SourceValue,
    problems: &mut Vec<String>,
) {
    use circuit_rust_proto::ledare::source_value::Transient;
    let Some(Transient::Pwl(pwl)) = &value.transient else {
        return;
    };
    let times: Vec<f64> = pwl.points.iter().map(|point| point.time_s).collect();
    if times.is_empty() || times.windows(2).any(|pair| pair[1] < pair[0]) {
        problems.push(format!("{place}: PWL times must be non-empty and sorted"));
    }
}

/// A matched group's name, as a reference names one: its members joined by
/// "+", "M1+M2": `_label`.
fn label(members: &[String]) -> String {
    circuit_references::group(members)
}

/// What a matched group's member of `kind` is, as problems name it; `None`
/// where a group's member may not be of `kind`. A member may also be an
/// instance, of one module: `_matchable`.
fn matchable(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Mosfet => Some("a MOSFET"),
        Kind::PdkResistor => Some("a PDK resistor"),
        Kind::PdkCapacitor => Some("a PDK capacitor"),
        Kind::PdkDiode
        | Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs
        | Kind::Switch => None,
    }
}

/// `Polarity.Name` of `polarity`, or [`Unsupported`] for a number that
/// names none, where the Python raises a `ValueError`.
fn polarity_name(polarity: &buffa::EnumValue<Polarity>) -> Result<&'static str, Unsupported> {
    match polarity.as_known() {
        Some(Polarity::POLARITY_UNSPECIFIED) => Ok("POLARITY_UNSPECIFIED"),
        Some(Polarity::NMOS) => Ok("NMOS"),
        Some(Polarity::PMOS) => Ok("PMOS"),
        None => Err(Unsupported(format!(
            "polarity {}, which names no polarity",
            polarity.to_i32()
        ))),
    }
}

/// What the members of a matched group share, as problems name it, in
/// its order: one unit, so that a member is a whole number of them (a
/// MOSFET's fingers times its multiplier, a resistor's or capacitor's
/// multiplier): `_unit`. Fails with [`Unsupported`] for a MOSFET of a
/// polarity that names none, and for a device of another kind, which
/// [`check_group`] never gives, as the Python raises a `ValueError` of
/// each.
fn unit(found: &Device) -> Result<Vec<(&'static str, String)>, Unsupported> {
    let other = |kind: Kind| {
        Err(Unsupported(format!(
            "{}, a {}, is of no matched group",
            found.name,
            kind.name()
        )))
    };
    let Some(value) = &found.kind else {
        return Err(Unsupported(format!(
            "device {} has no kind",
            quoted(&found.name)
        )));
    };
    match value {
        device::Kind::Mosfet(m) => Ok(vec![
            ("polarity", polarity_name(&m.polarity)?.to_string()),
            ("cell", m.cell.clone()),
            ("finger width", format!("{} nm", m.finger_width_nm)),
            ("length", format!("{} nm", m.length_nm)),
        ]),
        device::Kind::PdkResistor(r) => Ok(vec![
            ("cell", r.cell.clone()),
            ("width", format!("{} nm", r.width_nm)),
            ("length", format!("{} nm", r.length_nm)),
        ]),
        device::Kind::PdkCapacitor(c) => Ok(vec![
            ("cell", c.cell.clone()),
            ("width", format!("{} nm", c.width_nm)),
            ("length", format!("{} nm", c.length_nm)),
        ]),
        device::Kind::PdkDiode(_)
        | device::Kind::IdealResistor(_)
        | device::Kind::IdealCapacitor(_)
        | device::Kind::IdealInductor(_)
        | device::Kind::VoltageSource(_)
        | device::Kind::CurrentSource(_)
        | device::Kind::Vcvs(_)
        | device::Kind::Vccs(_)
        | device::Kind::Switch(_) => other(Kind::of(value)),
    }
}

/// `value` under `key` of `entries`, a dict's items in the order of their
/// first insertion, where it has none: `dict.setdefault`.
fn set_default<K: PartialEq, V>(entries: &mut Vec<(K, V)>, key: K, value: V) -> &mut V {
    let at = match entries.iter().position(|(known, _)| *known == key) {
        Some(at) => at,
        None => {
            entries.push((key, value));
            entries.len() - 1
        }
    };
    &mut entries[at].1
}

/// The problems of a matched group of `module`: fewer than two members, a
/// member named twice, no intents, members of more than one kind (MOSFETs,
/// PDK resistors, PDK capacitors, or instances of one module), or of more
/// than one unit. Unknown members are left to the caller: `_check_group`.
/// Fails with [`Unsupported`] for a MOSFET member of a polarity that names
/// none.
fn check_group(
    module: &Module,
    group: &MatchGroup,
    problems: &mut Vec<String>,
) -> Result<(), Unsupported> {
    let name = &module.name;
    let place = format!("{name}: matched group {}", label(&group.members));
    for member in duplicates(group.members.iter().map(String::as_str)) {
        problems.push(format!("{place} names {member} more than once"));
    }
    let distinct: BTreeSet<&str> = group.members.iter().map(String::as_str).collect();
    if distinct.len() < 2 {
        problems.push(format!(
            "{name}: a matched group needs at least two members"
        ));
    }
    if group.geometry.is_empty() && group.electrical.is_empty() {
        problems.push(format!("{place} has no intents"));
    }
    for property in &group.geometry {
        if !intents::is_geometry(property.to_i32()) {
            problems.push(format!(
                "{place} has unknown geometric intent {}",
                property.to_i32()
            ));
        }
    }
    for property in &group.electrical {
        if !intents::is_electrical(property.to_i32()) {
            problems.push(format!(
                "{place} has unknown electrical intent {}",
                property.to_i32()
            ));
        }
    }
    let found: HashMap<&str, &Device> = modules::devices(module)
        .iter()
        .map(|device| (device.name.as_str(), device))
        .collect();
    let instances: HashMap<&str, &str> = modules::instances(module)
        .iter()
        .map(|instance| (instance.name.as_str(), instance.module.as_str()))
        .collect();
    // Each member's kind, as problems name it, and the first member of
    // each, in the order of their first members.
    let mut kinds: Vec<(String, &str)> = Vec::new();
    let mut parts: Vec<&Device> = Vec::new();
    let mut first_comings: Vec<&str> = Vec::new();
    for member in &group.members {
        if !first_comings.contains(&member.as_str()) {
            first_comings.push(member);
        }
    }
    for member in first_comings {
        if let Some(of) = instances.get(member) {
            set_default(&mut kinds, format!("an instance of {of}"), member);
            continue;
        }
        let Some(&device) = found.get(member) else {
            continue;
        };
        let Some(kind) = devices::kind(device) else {
            continue;
        };
        let Some(what) = matchable(kind) else {
            let what = kind.name().replace('_', " ");
            let article = if what.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            problems.push(format!(
                "{place}: {member} is {article} {what}; a group's members are MOSFETs, PDK \
                 resistors, PDK capacitors or instances"
            ));
            continue;
        };
        set_default(&mut kinds, what.to_string(), member);
        parts.push(device);
    }
    if kinds.len() > 1 {
        let each: Vec<String> = kinds
            .iter()
            .map(|(kind, member)| format!("{member} {kind}"))
            .collect();
        problems.push(format!(
            "{place} has members of {} kinds: {}; a group's members are of one kind, or \
             instances of one module",
            kinds.len(),
            each.join(", ")
        ));
        return Ok(());
    }
    // Each property of the unit, with the first member of each value.
    let mut values: Vec<(&str, Vec<(String, &str)>)> = Vec::new();
    for device in parts {
        for (field, value) in unit(device)? {
            set_default(
                set_default(&mut values, field, Vec::new()),
                value,
                device.name.as_str(),
            );
        }
    }
    let differences: Vec<String> = values
        .iter()
        .filter(|(_, by)| by.len() > 1)
        .map(|(field, by)| {
            let each: Vec<String> = by
                .iter()
                .map(|(value, member)| format!("{value} ({member})"))
                .collect();
            format!("{field} {}", each.join(" and "))
        })
        .collect();
    if !differences.is_empty() {
        problems.push(format!(
            "{place} isn't made of one unit: {}",
            differences.join("; ")
        ));
    }
    Ok(())
}

/// A MOSFET's whole width in nm: its fingers' times their number and its
/// multiplier, `_width`, as Python's ints multiply them: 125 bits at most.
fn width(mosfet: &Mosfet) -> i128 {
    i128::from(mosfet.finger_width_nm) * i128::from(mosfet.fingers) * i128::from(mosfet.multiplier)
}

/// A product of an int and an int as Python's ints multiply them, exactly:
/// its sign and its magnitude's 192 bits, the high 64 and the low 128, of
/// which zero has no sign, so that two products are equal where their
/// values are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Product {
    negative: bool,
    high: u128,
    low: u128,
}

/// `a * b`, exactly: a width times a ratio's term, to 2^188.
fn product(a: i128, b: i64) -> Product {
    let (m, n) = (a.unsigned_abs(), u128::from(b.unsigned_abs()));
    // m * n = (m_high * 2^64 + m_low) * n, each partial product 128 bits
    // at most.
    let low_part = (m & u128::from(u64::MAX)) * n;
    let high_part = (m >> 64) * n;
    let low = low_part.wrapping_add(high_part << 64);
    let carry = u128::from(low < low_part);
    let high = (high_part >> 64) + carry;
    Product {
        negative: (a < 0) != (b < 0) && (high, low) != (0, 0),
        high,
        low,
    }
}

/// The greatest common divisor of two positive ints, `math.gcd`.
fn gcd(a: i64, b: i64) -> u64 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The problems of a dummy switch of `module` (`DummySwitch` in
/// circuit.proto): a ratio that isn't a positive fraction in lowest terms;
/// a dummy or a switch that isn't a MOSFET, or that is the other; a dummy
/// of another polarity, cell, length or bulk than its switch's; a node
/// that isn't one of the switch's, or that is a supply or ground; a dummy
/// whose drain and source aren't both on it; a switch whose gate isn't on
/// a clock port with a stated complement, or a dummy whose gate isn't on
/// that complement; and a dummy whose width isn't the ratio of its
/// switch's. Unknown names are left to the caller: `_check_dummy_switch`.
/// Fails with [`Unsupported`] for a dummy or a switch that is a device of
/// no kind, or a MOSFET of a polarity that names none.
fn check_dummy_switch(
    module: &Module,
    value: &DummySwitch,
    problems: &mut Vec<String>,
) -> Result<(), Unsupported> {
    let place = format!(
        "{}: dummy switch {} of {} on {}",
        module.name, value.dummy, value.switch, value.node
    );
    let ratio = intents::ratio(value);
    let fraction = value.numerator > 0 && value.denominator > 0;
    if !fraction {
        problems.push(format!("{place}: its ratio, {ratio}, isn't positive"));
    } else if gcd(value.numerator, value.denominator) != 1 {
        problems.push(format!(
            "{place}: its ratio, {ratio}, isn't in lowest terms"
        ));
    }
    if value.dummy == value.switch {
        problems.push(format!("{place}: a device can't be its own dummy switch"));
        return Ok(());
    }
    let named: HashMap<&str, &Device> = modules::devices(module)
        .iter()
        .map(|device| (device.name.as_str(), device))
        .collect();
    let instances: HashSet<&str> = modules::instances(module)
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    let mut found: [Option<&Mosfet>; 2] = [None, None];
    for (at, (role, name)) in [("dummy", &value.dummy), ("switch", &value.switch)]
        .into_iter()
        .enumerate()
    {
        let device = named.get(name.as_str()).copied();
        if let Some(Device {
            kind: Some(device::Kind::Mosfet(mosfet)),
            ..
        }) = device
        {
            found[at] = Some(&**mosfet);
        } else if device.is_some() || instances.contains(name.as_str()) {
            let what = match device {
                None => "an instance",
                Some(device) => match devices::kind(device) {
                    Some(kind) => kind.name(),
                    None => {
                        return Err(Unsupported(format!(
                            "device {} has no kind",
                            quoted(&device.name)
                        )));
                    }
                },
            };
            problems.push(format!(
                "{place}: the {role} {name} is {what}, not a MOSFET"
            ));
        }
    }
    let [Some(dummy), Some(switch)] = found else {
        return Ok(());
    };
    let polarities = (
        polarity_name(&dummy.polarity)?,
        polarity_name(&switch.polarity)?,
    );
    let compared = [
        (
            "polarity",
            polarities.0.to_string(),
            polarities.1.to_string(),
        ),
        ("cell", dummy.cell.clone(), switch.cell.clone()),
        (
            "length",
            format!("{} nm", dummy.length_nm),
            format!("{} nm", switch.length_nm),
        ),
        ("bulk", dummy.b.clone(), switch.b.clone()),
    ];
    let differences: Vec<String> = compared
        .iter()
        .filter(|(_, a, b)| a != b)
        .map(|(field, a, b)| format!("{field} {a} ({}) and {b} ({})", value.dummy, value.switch))
        .collect();
    if !differences.is_empty() {
        problems.push(format!(
            "{place}: the dummy and its switch differ in {}",
            differences.join("; ")
        ));
    }
    if value.node != switch.d && value.node != switch.s {
        problems.push(format!(
            "{place}: {} is neither the switch's drain, {}, nor its source, {}",
            value.node, switch.d, switch.s
        ));
    }
    if dummy.d != value.node || dummy.s != value.node {
        problems.push(format!(
            "{place}: the dummy's drain and source are on {} and {}, not both on {}",
            dummy.d, dummy.s, value.node
        ));
    }
    let ports: HashMap<&str, &circuit_rust_proto::ledare::Port> = module
        .ports
        .iter()
        .map(|port| (port.name.as_str(), port))
        .collect();
    if let Some(node) = ports.get(value.node.as_str())
        && (node.role == port::Role::SUPPLY || node.role == port::Role::GROUND)
    {
        problems.push(format!(
            "{place}: {} is a supply or ground, which a switch injects no charge into",
            value.node
        ));
    }
    let clock = ports.get(switch.g.as_str());
    let complements = intents::complements(module);
    if !clock.is_some_and(|clock| clock.role == port::Role::CLOCK) {
        problems.push(format!(
            "{place}: the switch's gate is on {}, which is no clock port",
            switch.g
        ));
    } else if let Some(complement) = complements.get(switch.g.as_str()) {
        if dummy.g != *complement {
            problems.push(format!(
                "{place}: the dummy's gate is on {}, not on {complement}, the complement of \
                 the switch's clock, {}",
                dummy.g, switch.g
            ));
        }
    } else {
        problems.push(format!(
            "{place}: the switch's clock, {}, states no complement: state it on both ports, \
             each naming the other (clock(\"{}\", complement=...))",
            switch.g, switch.g
        ));
    }
    if fraction
        && product(width(dummy), value.denominator) != product(width(switch), value.numerator)
    {
        problems.push(format!(
            "{place}: the dummy is {} nm wide, not {ratio} of the switch's {} nm",
            width(dummy),
            width(switch)
        ));
    }
    Ok(())
}

/// The problems of a differential pair of `module` (`DifferentialPair` in
/// circuit.proto): a device paired with itself, a part that isn't a MOSFET,
/// MOSFETs of different polarities, gates on one net, no single shared
/// source/drain net, a shorted drain/source on either device, or a shared
/// source that is a supply, ground or gate of the pair. Unknown names are
/// left to the caller: `_check_differential_pair`. Fails with
/// [`Unsupported`] on a device of no kind or a MOSFET of a polarity that
/// names none, as [`check_dummy_switch`] fails.
fn check_differential_pair(
    module: &Module,
    value: &DifferentialPair,
    problems: &mut Vec<String>,
) -> Result<(), Unsupported> {
    let place = format!(
        "{}: differential pair {} and {}",
        module.name, value.a, value.b
    );
    if value.a == value.b {
        problems.push(format!("{place}: a device can't be paired with itself"));
        return Ok(());
    }
    let named: HashMap<&str, &Device> = modules::devices(module)
        .iter()
        .map(|device| (device.name.as_str(), device))
        .collect();
    let instances: HashSet<&str> = modules::instances(module)
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    let mut found: [Option<&Mosfet>; 2] = [None, None];
    for (at, name) in [&value.a, &value.b].into_iter().enumerate() {
        let device = named.get(name.as_str()).copied();
        if let Some(Device {
            kind: Some(device::Kind::Mosfet(mosfet)),
            ..
        }) = device
        {
            found[at] = Some(&**mosfet);
        } else if device.is_some() || instances.contains(name.as_str()) {
            let what = match device {
                None => "an instance",
                Some(device) => match devices::kind(device) {
                    Some(kind) => kind.name(),
                    None => {
                        return Err(Unsupported(format!(
                            "device {} has no kind",
                            quoted(&device.name)
                        )));
                    }
                },
            };
            problems.push(format!("{place}: {name} is {what}, not a MOSFET"));
        }
    }
    let [Some(one), Some(other)] = found else {
        return Ok(());
    };
    let (first_polarity, second_polarity) = (
        polarity_name(&one.polarity)?,
        polarity_name(&other.polarity)?,
    );
    if first_polarity != second_polarity {
        problems.push(format!(
            "{place}: {first_polarity} ({}) and {second_polarity} ({}) have different polarities",
            value.a, value.b
        ));
    }
    if one.g == other.g {
        problems.push(format!(
            "{place}: both gates are on {}, not distinct nets",
            quoted(&one.g)
        ));
    }
    let ends_a: BTreeSet<&str> = [one.d.as_str(), one.s.as_str()].into();
    let ends_b: BTreeSet<&str> = [other.d.as_str(), other.s.as_str()].into();
    let shared: Vec<&str> = ends_a.intersection(&ends_b).copied().collect();
    match shared.as_slice() {
        [] => problems.push(format!(
            "{place}: {} ({}, {}) and {} ({}, {}) share no source or drain net",
            value.a, one.d, one.s, value.b, other.d, other.s
        )),
        [first, second] => problems.push(format!(
            "{place}: {} and {} share both source and drain ({first} and {second}), leaving no \
             distinct drains",
            value.a, value.b
        )),
        [tail] => {
            if one.d == one.s {
                problems.push(format!(
                    "{place}: {}'s drain and source are both on {}, leaving no distinct drain",
                    value.a,
                    quoted(tail)
                ));
            }
            if other.d == other.s {
                problems.push(format!(
                    "{place}: {}'s drain and source are both on {}, leaving no distinct drain",
                    value.b,
                    quoted(tail)
                ));
            }
            if is_supply(module, tail) {
                problems.push(format!(
                    "{place}: their shared source, {}, is a supply or ground",
                    quoted(tail)
                ));
            }
            if *tail == one.g || *tail == other.g {
                problems.push(format!(
                    "{place}: their shared source, {}, is also a gate of the pair",
                    quoted(tail)
                ));
            }
        }
        _ => unreachable!("each MOSFET has at most two source/drain nets"),
    }
    Ok(())
}

/// The problems of the port groups that `module`'s ports state
/// (`Port.group`): an invalid group name (not matching `is_name`), or a
/// group whose members do not form one contiguous run in `module.ports`:
/// `_check_port_groups`.
fn check_port_groups(module: &Module, problems: &mut Vec<String>) {
    let mut closed: HashSet<&str> = HashSet::new();
    let mut reported_split: HashSet<&str> = HashSet::new();
    let mut reported_invalid: HashSet<&str> = HashSet::new();
    let mut current = "";
    for port in &module.ports {
        let group = port.group.as_str();
        if group != current {
            if !current.is_empty() {
                closed.insert(current);
            }
            current = group;
            if !group.is_empty() && closed.contains(group) && reported_split.insert(group) {
                problems.push(format!(
                    "{}: port group {} is not contiguous",
                    module.name,
                    quoted(group)
                ));
            }
        }
        if !group.is_empty() && !names::is_name(group) && reported_invalid.insert(group) {
            problems.push(format!(
                "{}: invalid port group name {}",
                module.name,
                quoted(group)
            ));
        }
    }
}

/// The problems of the complements that `module`'s ports state
/// (`Port.complement`): of a port that isn't a clock port, a port of its
/// own, another that isn't a clock port or no port of the module, and one
/// that doesn't name the port back, stating none or another. A port that
/// several name and that names none has one message, naming them all; a
/// port whose complement states one that is itself refused has none:
/// `_check_complements`.
fn check_complements(module: &Module, problems: &mut Vec<String>) {
    let ports: HashMap<&str, &circuit_rust_proto::ledare::Port> = module
        .ports
        .iter()
        .map(|port| (port.name.as_str(), port))
        .collect();
    // The ports that name each port that states no complement, by its
    // name, in the order of their first.
    let mut unanswered: Vec<(&str, Vec<&str>)> = Vec::new();
    for port in &module.ports {
        if port.complement.is_empty() {
            continue;
        }
        let place = format!(
            "{}: port {} states {} as its complement",
            module.name, port.name, port.complement
        );
        let other = ports.get(port.complement.as_str()).copied();
        if port.role != port::Role::CLOCK {
            problems.push(format!("{place}, but is no clock port"));
        } else if port.complement == port.name {
            problems.push(format!("{place}: a clock can't be its own complement"));
        } else if let Some(other) = other {
            if other.role != port::Role::CLOCK {
                problems.push(format!("{place}, which is no clock port"));
            } else if other.complement.is_empty() {
                set_default(&mut unanswered, other.name.as_str(), Vec::new())
                    .push(port.name.as_str());
            } else if other.complement != port.name {
                let named = ports.get(other.complement.as_str()).copied();
                // `other`'s own statement is refused.
                if named.is_none_or(|named| {
                    std::ptr::eq(named, other) || named.role != port::Role::CLOCK
                }) {
                    continue;
                }
                problems.push(format!(
                    "{place}, but {} states {} as its own; a clock has one complement, stated \
                     on both ports, each naming the other",
                    other.name, other.complement
                ));
            }
        } else {
            problems.push(format!("{place}, which is no port of the module"));
        }
    }
    for (name, by) in unanswered {
        match by.as_slice() {
            [one] => problems.push(format!(
                "{}: port {one} states {name} as its complement, but {name} states none: state \
                 it on both ports, each naming the other (clock(\"{name}\", complement=\"{one}\"))",
                module.name
            )),
            [rest @ .., last] => problems.push(format!(
                "{}: ports {} and {last} state {name} as their complement, but {name} states \
                 none; a clock has one complement, stated on both ports, each naming the other",
                module.name,
                rest.join(", ")
            )),
            [] => {}
        }
    }
}

/// Whether `kind` is a symmetric or a mirrored pair.
fn is_pair(kind: &Option<intent::Kind>) -> bool {
    matches!(
        kind,
        Some(intent::Kind::Symmetry(_) | intent::Kind::Mirrored(_))
    )
}

/// Whether `module` has a port named `net` that is a supply or ground.
fn is_supply(module: &Module, net: &str) -> bool {
    module.ports.iter().any(|port| {
        port.name == net && (port.role == port::Role::SUPPLY || port.role == port::Role::GROUND)
    })
}

/// The problems of `module`'s netlist, `netlist`, of `modules`: its nets,
/// its instances and devices and their names, what they connect, and its
/// intents: `_check_netlist`. Fails with [`Unsupported`] as
/// [`check_group`] and [`check_dummy_switch`] fail.
fn check_netlist(
    module: &Module,
    netlist: &Netlist,
    modules: &Modules,
    problems: &mut Vec<String>,
) -> Result<(), Unsupported> {
    let name = &module.name;
    let nets: HashSet<&str> = netlist.nets.iter().map(String::as_str).collect();
    for net in duplicates(netlist.nets.iter().map(String::as_str)) {
        problems.push(format!(
            "{name}: net {} is declared more than once",
            quoted(net)
        ));
    }
    for net in &netlist.nets {
        if !names::is_net_name(net) {
            problems.push(format!("{name}: invalid net name {}", quoted(net)));
        }
    }
    for (earlier, net) in case_clashes(netlist.nets.iter().map(String::as_str)) {
        problems.push(format!(
            "{name}: nets {} and {} differ only in case, which SPICE does not distinguish",
            quoted(earlier),
            quoted(net)
        ));
    }
    for port in &module.ports {
        if !nets.contains(port.name.as_str()) {
            problems.push(format!("{name}: port {} has no net", quoted(&port.name)));
        }
    }
    if module.kind == module::Kind::MANUFACTURABLE {
        let mut seen: HashSet<&str> = HashSet::new();
        for net in &netlist.nets {
            if let Some(first) = extracted_device_name(net)
                && seen.insert(net)
            {
                problems.push(format!(
                    "{name}: net {} begins with {first}, a name that the extraction gives a \
                     device (X0, X1, ...): ngspice would read the net's extracted nodes \
                     ({net}.t0, ...) as nodes inside that device; rename it",
                    quoted(net)
                ));
            }
        }
    }

    let element_names: Vec<&str> = netlist
        .instances
        .iter()
        .map(|instance| instance.name.as_str())
        .chain(netlist.devices.iter().map(|device| device.name.as_str()))
        .collect();
    for duplicate in duplicates(element_names.iter().copied()) {
        problems.push(format!(
            "{name}: {} is defined more than once",
            quoted(duplicate)
        ));
    }
    for element in &element_names {
        if !names::is_name(element) {
            problems.push(format!(
                "{name}: invalid instance or device name {}",
                quoted(element)
            ));
        }
    }
    for (earlier, element) in case_clashes(element_names.iter().copied()) {
        problems.push(format!(
            "{name}: {} and {} differ only in case, which SPICE does not distinguish",
            quoted(earlier),
            quoted(element)
        ));
    }

    let manufacturable = module.kind == module::Kind::MANUFACTURABLE;
    for instance in &netlist.instances {
        let place = format!("{name}/{}", instance.name);
        let Some(target) = modules.get(&instance.module) else {
            problems.push(format!(
                "{place}: no module named {}",
                quoted(&instance.module)
            ));
            continue;
        };
        if manufacturable && target.kind != module::Kind::MANUFACTURABLE {
            problems.push(format!(
                "{place}: manufacturable module instantiates non-manufacturable module {}",
                quoted(&target.name)
            ));
        }
        let ports: Vec<&str> = target.ports.iter().map(|port| port.name.as_str()).collect();
        let connected: Vec<&str> = instance
            .connections
            .iter()
            .map(|connection| connection.port.as_str())
            .collect();
        for duplicate in duplicates(connected.iter().copied()) {
            problems.push(format!(
                "{place}: port {} is connected more than once",
                quoted(duplicate)
            ));
        }
        for port in &ports {
            if !connected.contains(port) {
                problems.push(format!("{place}: port {} is not connected", quoted(port)));
            }
        }
        for connection in &instance.connections {
            if !ports.contains(&connection.port.as_str()) {
                problems.push(format!(
                    "{place}: module {} has no port {}",
                    quoted(&target.name),
                    quoted(&connection.port)
                ));
            }
            if !nets.contains(connection.net.as_str()) {
                problems.push(format!(
                    "{place}: undeclared net {}",
                    quoted(&connection.net)
                ));
            }
        }
    }

    for device in &netlist.devices {
        let place = format!("{name}/{}", device.name);
        let Some(kind) = &device.kind else {
            problems.push(format!("{place}: device has no kind"));
            continue;
        };
        let of = Kind::of(kind);
        if manufacturable && devices::facts(of).ideal {
            problems.push(format!(
                "{place}: ideal {} in a manufacturable module",
                of.name()
            ));
        }
        // A device of a kind has its terminals.
        for (terminal, net) in devices::terminals(device).unwrap_or_default() {
            if !nets.contains(net) {
                problems.push(format!(
                    "{place}: terminal {terminal} on undeclared net {}",
                    quoted(net)
                ));
            }
        }
        check_device(&place, kind, problems);
    }

    let members: HashSet<&str> = element_names.iter().copied().collect();
    let mut grouped: HashSet<BTreeSet<&str>> = HashSet::new();
    // Each dummy switch's dummy, each switch's node, and each MOSFET in a
    // differential pair, with the partners stated for them, which the Python
    // sorts.
    let mut dummies: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut switched: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    let mut differential: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    // The first device of a name, `next(d for d in netlist.devices if
    // d.name == name)`.
    let first_device = |name: &str| netlist.devices.iter().find(|device| device.name == name);
    for intent in &netlist.intents {
        let Some(kind) = &intent.kind else {
            problems.push(format!("{name}: intent has no kind"));
            continue;
        };
        let referenced: Vec<&str> = match kind {
            intent::Kind::Match(group) => {
                let referenced: Vec<&str> = group.members.iter().map(String::as_str).collect();
                let set: BTreeSet<&str> = referenced.iter().copied().collect();
                if grouped.contains(&set) {
                    problems.push(format!(
                        "{name}: two matched groups have the members {}; normalize their \
                         intents first",
                        label(&group.members)
                    ));
                }
                grouped.insert(set);
                check_group(module, group, problems)?;
                referenced
            }
            intent::Kind::Symmetry(pair) => vec![pair.a.as_str(), pair.b.as_str()],
            intent::Kind::Mirrored(pair) => vec![pair.a.as_str(), pair.b.as_str()],
            intent::Kind::DifferentialPair(pair) => {
                if pair.a != pair.b {
                    differential
                        .entry(pair.a.as_str())
                        .or_default()
                        .push(pair.b.as_str());
                    differential
                        .entry(pair.b.as_str())
                        .or_default()
                        .push(pair.a.as_str());
                }
                check_differential_pair(module, pair, problems)?;
                vec![pair.a.as_str(), pair.b.as_str()]
            }
            intent::Kind::Sensitive(value) => {
                check_classified(module, netlist, &nets, "sensitive", &value.net, problems);
                Vec::new()
            }
            intent::Kind::Aggressor(value) => {
                check_classified(module, netlist, &nets, "aggressor", &value.net, problems);
                Vec::new()
            }
            intent::Kind::SpeedCritical(value) => {
                check_classified(
                    module,
                    netlist,
                    &nets,
                    "speed_critical",
                    &value.net,
                    problems,
                );
                Vec::new()
            }
            intent::Kind::ResistanceCritical(value) => {
                check_classified(
                    module,
                    netlist,
                    &nets,
                    "resistance_critical",
                    &value.net,
                    problems,
                );
                Vec::new()
            }
            intent::Kind::AgingCritical(value) => {
                let device = value.device.as_str();
                let placed = first_device(device);
                if members.contains(device)
                    && !matches!(
                        placed.and_then(|placed| placed.kind.as_ref()),
                        Some(device::Kind::Mosfet(_))
                    )
                {
                    problems.push(format!(
                        "{name}: aging_critical names {}, which is no MOSFET of the module",
                        quoted(device)
                    ));
                }
                vec![device]
            }
            intent::Kind::DummySwitch(switch) => {
                dummies
                    .entry(switch.dummy.as_str())
                    .or_default()
                    .push(format!(
                        "of {} on {}, {} as wide",
                        switch.switch,
                        switch.node,
                        intents::ratio(switch)
                    ));
                switched
                    .entry((switch.switch.as_str(), switch.node.as_str()))
                    .or_default()
                    .push(switch.dummy.as_str());
                check_dummy_switch(module, switch, problems)?;
                vec![switch.dummy.as_str(), switch.switch.as_str()]
            }
            intent::Kind::ForwardBiased(value) => {
                if !matches!(
                    first_device(&value.device).and_then(|device| device.kind.as_ref()),
                    Some(device::Kind::Mosfet(_))
                ) {
                    problems.push(format!(
                        "{name}: forward_biased names {}, which isn't a MOSFET of the module: a \
                         placed block states its own",
                        quoted(&value.device)
                    ));
                }
                if value.terminal != "d" && value.terminal != "s" {
                    problems.push(format!(
                        "{name}: forward_biased's terminal of {} is {}; a junction with the body \
                         is at \"d\" or \"s\"",
                        quoted(&value.device),
                        quoted(&value.terminal)
                    ));
                }
                // `not value.why.strip()`.
                if value.why.chars().all(python_format::is_space) {
                    problems.push(format!(
                        "{name}: forward_biased of {} gives no reason; say what forward-biases it",
                        quoted(&value.device)
                    ));
                }
                vec![value.device.as_str()]
            }
            intent::Kind::MirrorParasitics(value) => {
                if !value.capacitance && !value.resistance {
                    problems.push(format!(
                        "{name}: mirror equality needs capacitance or resistance"
                    ));
                }
                for net in &value.nets {
                    if !netlist.nets.contains(net) {
                        problems.push(format!(
                            "{name}: mirror equality refers to unknown net {}",
                            quoted(net)
                        ));
                    }
                }
                problems.extend(
                    electrical::exclusion_errors(value, &netlist.nets)
                        .into_iter()
                        .map(|error| format!("{name}: {error}")),
                );
                if !netlist.intents.iter().any(|other| is_pair(&other.kind)) {
                    problems.push(format!(
                        "{name}: mirror equality needs symmetric or mirrored pairs"
                    ));
                }
                Vec::new()
            }
        };
        for member in referenced {
            if !members.contains(member) {
                problems.push(format!(
                    "{name}: intent refers to unknown {}",
                    quoted(member)
                ));
            }
        }
    }
    for (dummy, of) in &dummies {
        if of.len() > 1 {
            problems.push(format!(
                "{name}: {dummy} is stated a dummy switch {} times ({}); a device is the dummy \
                 switch of one switch on one node",
                of.len(),
                of.join("; ")
            ));
        }
    }
    for ((switch, node), stated) in &switched {
        if stated.len() > 1 {
            problems.push(format!(
                "{name}: {switch} has {} dummy switches on {node} ({}); a switch has one on \
                 each of its nodes",
                stated.len(),
                stated.join(", ")
            ));
        }
    }
    for (device, partners) in &differential {
        if partners.len() > 1 {
            problems.push(format!(
                "{name}: {device} is in {} differential pairs ({}); a MOSFET belongs to one \
                 differential pair",
                partners.len(),
                partners.join(", ")
            ));
        }
    }
    Ok(())
}

/// The problems of a net that `module`'s intent of `kind` classifies
/// (sensitive, aggressor, speed critical or resistance critical): a net
/// that the netlist lacks, a supply or ground, and a resistance critical
/// net that no device's cuts carry.
fn check_classified(
    module: &Module,
    netlist: &Netlist,
    nets: &HashSet<&str>,
    kind: &str,
    net: &str,
    problems: &mut Vec<String>,
) {
    let name = &module.name;
    if !nets.contains(net) {
        problems.push(format!(
            "{name}: {kind} refers to unknown net {}",
            quoted(net)
        ));
    }
    if is_supply(module, net) {
        problems.push(format!(
            "{name}: {kind} net {} is a supply or ground",
            quoted(net)
        ));
    }
    if kind == "resistance_critical"
        && nets.contains(net)
        && !netlist
            .devices
            .iter()
            .any(|device| intents::carrying(device, &[net]))
    {
        problems.push(format!(
            "{name}: resistance_critical net {} has no transistor's source or drain nor a PDK \
             resistor's end on it, whose cuts would be drawn as a matched device's; a placed \
             block states its own",
            quoted(net)
        ));
    }
}

/// Each instantiation cycle of `modules`, as the Python's depth-first
/// search finds it: from each module in the modules' order, each netlist's
/// instances of the package's modules in their order, a module met again
/// on the way a cycle, named with the way to it: `_check_cycles`. The way
/// is a stack of the search's own, each frame a module and the instance
/// that it has come to, where the Python's `visit` recurses.
fn check_cycles(modules: &Modules, problems: &mut Vec<String>) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        Visiting,
        Done,
    }
    let mut state: HashMap<&str, State> = HashMap::new();
    for (root, _) in modules.iter() {
        if state.get(root) == Some(&State::Done) {
            continue;
        }
        state.insert(root, State::Visiting);
        let mut way: Vec<(&str, usize)> = vec![(root, 0)];
        while let Some(top) = way.last_mut() {
            let (name, next) = *top;
            let instances = modules.get(name).map_or(&[][..], modules::instances);
            let Some(instance) = instances.get(next) else {
                state.insert(name, State::Done);
                way.pop();
                continue;
            };
            top.1 += 1;
            let Some(child) = modules.get(&instance.module) else {
                continue;
            };
            let child = child.name.as_str();
            match state.get(child) {
                Some(State::Done) => {}
                Some(State::Visiting) => {
                    let mut names: Vec<&str> = way.iter().map(|(name, _)| *name).collect();
                    names.push(child);
                    problems.push(format!("instantiation cycle: {}", names.join(" -> ")));
                }
                None => {
                    state.insert(child, State::Visiting);
                    way.push((child, 0));
                }
            }
        }
    }
}

/// The problems of `module`'s pairs, which a valid package's module with
/// symmetric or mirrored pairs has: a sensitive net whose mirror image
/// isn't sensitive, and its symmetry's and its mirror parasitics'
/// exclusions' errors, which fail it, as the Python's `try` reads them.
fn check_pairs(
    module: &Module,
    modules: &Modules,
    problems: &mut Vec<String>,
) -> Result<(), electrical::Failure> {
    let images = symmetry::partial(modules, &module.name)?;
    let sensitive = intents::classified_nets(module, Classification::Sensitive);
    for net in &sensitive {
        let image = images.get(*net).map_or(*net, String::as_str);
        if !sensitive.contains(image) {
            problems.push(format!(
                "{}: sensitive net {}'s mirror image {} must be sensitive too",
                module.name,
                quoted(net),
                quoted(image)
            ));
        }
    }
    for intent in modules::intents(module) {
        if let Some(intent::Kind::MirrorParasitics(value)) = &intent.kind {
            electrical::exclusions(value, modules, &module.name)?;
        }
    }
    Ok(())
}

/// The [`Unsupported`] that stands for a failure of the floating gates or
/// the symmetry of a package in which validation finds no problem, which
/// can't fail: each fails only on a module, a part or a port that the
/// package lacks, a device of no kind, or a module that places itself,
/// which validation refuses first.
fn unreachable(what: &str, failure: impl fmt::Display) -> Unsupported {
    Unsupported(format!("{what} of a valid package: {failure}"))
}

/// Every rule that `package` breaks, in the Python's order; none where it
/// is valid. The floating gates and the modules' pairs are checked only
/// where it breaks no other. Fails with [`Unsupported`] on a MOSFET of a
/// polarity that names none in a matched group or a dummy switch, or a
/// dummy switch's dummy or switch that is a device of no kind, as the
/// Python raises a `ValueError` of each.
pub fn problems(package: &Package) -> Result<Vec<String>, Unsupported> {
    let mut found = Vec::new();
    for duplicate in duplicates(package.modules.iter().map(|module| module.name.as_str())) {
        found.push(format!(
            "module {} is defined more than once",
            quoted(duplicate)
        ));
    }
    let modules = Modules::of(package);
    if !package.top.is_empty() && modules.get(&package.top).is_none() {
        found.push(format!(
            "top module {} is not defined",
            quoted(&package.top)
        ));
    }

    for module in &package.modules {
        let name = &module.name;
        if !names::is_module_name(name) {
            found.push(format!(
                "invalid module name {} (names start with a letter)",
                quoted(name)
            ));
        }
        match module.kind.as_known() {
            Some(module::Kind::KIND_UNSPECIFIED) => {
                found.push(format!("{name}: kind is unspecified"));
            }
            Some(module::Kind::MANUFACTURABLE | module::Kind::TESTBENCH) => {}
            // A number of no kind would hold ideal elements, which only a
            // testbench may, as a manufacturable module's rules pass it by.
            None => found.push(format!(
                "{name}: kind {} names no module kind",
                module.kind.to_i32()
            )),
        }
        for duplicate in duplicates(module.ports.iter().map(|port| port.name.as_str())) {
            found.push(format!(
                "{name}: port {} is declared more than once",
                quoted(duplicate)
            ));
        }
        check_port_groups(module, &mut found);
        check_complements(module, &mut found);
        match &module.body {
            Some(module::Body::Netlist(netlist)) => {
                check_netlist(module, netlist, &modules, &mut found)?;
            }
            // A module of cards is the simulator's to check, where it writes
            // its cards (ledare/toolbox/ngspice/compile/body.rs).
            Some(module::Body::Cards(_)) => {}
            None => found.push(format!("{name}: module has no body")),
        }
    }

    check_cycles(&modules, &mut found);
    if !found.is_empty() {
        return Ok(found);
    }
    found.extend(
        floating::gates(&modules).map_err(|failure| unreachable("the floating gates", failure))?,
    );
    for module in &package.modules {
        if !modules::intents(module)
            .iter()
            .any(|intent| is_pair(&intent.kind))
        {
            continue;
        }
        // Symmetric pairs must be a symmetry of the circuit, and mirrored
        // pairs alike, but in no symmetry (see symmetry::partial).
        match check_pairs(module, &modules, &mut found) {
            Ok(()) => {}
            Err(electrical::Failure::Symmetry(words)) => found.push(words),
            Err(electrical::Failure::Exclusion(words)) => {
                found.push(format!("{}: {words}", module.name));
            }
            Err(
                failure @ (electrical::Failure::Missing(_) | electrical::Failure::Unsupported(_)),
            ) => return Err(unreachable("the symmetry", failure)),
        }
    }
    Ok(found)
}

/// Fails with [`Failure::Circuit`] where `package` breaks any rule, and
/// with [`Failure::Unsupported`] where [`problems`] fails.
pub fn validate(package: &Package) -> Result<(), Failure> {
    let found = problems(package)?;
    if found.is_empty() {
        return Ok(());
    }
    Err(Failure::Circuit(CircuitError { problems: found }))
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;
