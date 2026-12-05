// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's comparison of matched groups (`compare_groups`):
//! each matched group of the top module, member with
//! member, by its explicit electrical intents, on the nets that its members
//! share. MOSFETs' drops (their terminals' mean potentials, with every
//! device's current at the operating point flowing into the net) and
//! coupling (each drain's capacitance to the net, per unit finger);
//! resistors' and capacitors' drops (the share of each member's voltage
//! that its wiring takes) and coupling (each other end's capacitance to the
//! net, per unit). See mirror.py's docstring for what each rule means and
//! why its limits are what they are.
//!
//! Every name, count, order, limit's expression and refusal is the one that
//! mirror.py's comparison of the groups gave, which this crate replaced
//! (proposals/done/layout_in_rust.md, step 16h); the potentials are solved
//! (`networks`), on sign-off's sparse LU, and their means are NumPy's
//! (`signoff_numpy::sum`).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use circuit::devices::{self, Kind};
use circuit::electrical::Comparison as Quantity;
use circuit_rust_proto::ledare::{
    Device, MatchGroup, Mosfet, Package, device, intent,
    match_group::{Electrical, Geometry},
    module::Body,
};
use pdk_rust_proto::ledare::Pdk;

use crate::Raised;
use crate::allocation::{self, Sizes, Sizing};
use crate::calibration::{Calibrated, OperatingPoint, PassiveUnit, Units};
use crate::cards::Card;
use crate::compare::{self, Mirrors};
use crate::networks::{self, MIRROR_ERROR, Resistor};
use crate::parasitics;
use net_names as names;

#[cfg(test)]
#[path = "groups_tests.rs"]
pub(crate) mod tests;

/// The rules' names, as reports and known violations name them
/// (mirror_rules.py's).
pub const DROPS: &str = "same drops";
pub const COUPLING: &str = "same coupling";

/// Two members' drops may differ by this fraction of the random spread of
/// their gate voltages' difference, or of their values'.
const MISMATCH_FRACTION: f64 = 0.1;

/// Below this current per unit finger the members are off (`_OFF_AMPERES`).
const OFF_AMPERES: f64 = 1e-9;

/// Below this voltage across a passive the share of it isn't compared
/// (`_OFF_VOLTS`).
const OFF_VOLTS: f64 = 1e-3;

/// Why a passive group isn't compared where no units' spread was measured
/// (`_NO_UNITS`).
const NO_UNITS: &str = "no spread of two of its units was measured";

/// A value matches its mirror image's if they differ by at most the absolute
/// tolerance plus the relative of the larger: capacitances in fF.
const CAPACITANCE_TOLERANCE: (f64, f64) = compare::CAPACITANCE_TOLERANCE;

/// Two members of a matched group compared on a net that they share
/// (`MemberComparison`).
#[derive(Clone, Debug, PartialEq)]
pub struct MemberComparison {
    pub net: String,
    pub member: String,
    pub value: f64,
    pub other: String,
    pub other_value: f64,
    pub limit: f64,
    /// "V" for the drops, "fF" for the coupling, "" for a passive's shares.
    pub unit: &'static str,
}

impl MemberComparison {
    pub fn difference(&self) -> f64 {
        (self.value - self.other_value).abs()
    }

    /// Whether the values differ by more than the limit.
    pub fn short(&self) -> bool {
        self.difference() > self.limit
    }

    /// The difference over the limit.
    pub fn excess(&self) -> f64 {
        if self.limit > 0.0 {
            self.difference() / self.limit
        } else if self.difference() != 0.0 {
            f64::INFINITY
        } else {
            0.0
        }
    }
}

/// A parasitic rule of a group's level: its members' comparisons, or why it
/// wasn't measured (`RuleComparison`).
#[derive(Clone, Debug, PartialEq)]
pub struct RuleComparison {
    pub rule: &'static str,
    pub comparisons: Vec<MemberComparison>,
    pub not_checked: String,
    pub covered: usize,
    pub finger_current: f64,
    pub unit_sigma: f64,
    pub unit_spread: f64,
    pub resting: String,
    pub passive: bool,
}

impl RuleComparison {
    fn of(rule: &'static str) -> RuleComparison {
        RuleComparison {
            rule,
            comparisons: Vec::new(),
            not_checked: String::new(),
            covered: 0,
            finger_current: 0.0,
            unit_sigma: 0.0,
            unit_spread: 0.0,
            resting: String::new(),
            passive: false,
        }
    }

    fn unchecked(rule: &'static str, why: impl Into<String>) -> RuleComparison {
        RuleComparison {
            not_checked: why.into(),
            ..RuleComparison::of(rule)
        }
    }

    /// The comparisons whose values differ by more than their limits.
    pub fn shortfalls(&self) -> Vec<&MemberComparison> {
        self.comparisons.iter().filter(|c| c.short()).collect()
    }

    /// The comparison furthest over its limit, or nearest it, which the
    /// report names: of those tied with the greatest excess (`tied`), of its
    /// verdict, the first, so that no solver's last bits name another
    /// (decisions/signoff.md, "Of tied places, the first is named").
    /// Where none ties, as of a NaN, the first of the greatest, as Python's
    /// `max` kept it. Its figures, and every verdict, are the comparisons'
    /// own.
    pub fn worst(&self) -> Option<&MemberComparison> {
        let mut most: Option<&MemberComparison> = None;
        for c in &self.comparisons {
            if most.is_none_or(|w| c.excess() > w.excess()) {
                most = Some(c);
            }
        }
        let most = most?;
        self.comparisons
            .iter()
            .find(|c| c.short() == most.short() && tied(c.excess(), most.excess()))
            .or(Some(most))
    }
}

/// Two figures within this of the larger are tied: ties.py's `TIES`
/// (ledare/signoff/electromigration), far above a solve's rounding and far
/// below anything physical, which the crate can't read.
pub const TIES: f64 = 1e-6;

/// Whether `a` and `b` are tied (`TIES`): a figure that isn't finite ties
/// only with one equal to it.
fn tied(a: f64, b: f64) -> bool {
    if !(a.is_finite() && b.is_finite()) {
        return a == b;
    }
    (a - b).abs() <= TIES * a.abs().max(b.abs())
}

/// A matched group of the top module and the rules that its level asks for
/// (`GroupComparison`), and its members in its name's order
/// (`GroupParasitics.members`).
#[derive(Clone, Debug, PartialEq)]
pub struct GroupComparison {
    pub group: String,
    pub members: Vec<String>,
    pub level: String,
    pub rules: Vec<RuleComparison>,
    pub not_checked: String,
}

/// The matched groups of `package`'s top module (`groups`).
pub fn groups(package: &Package) -> Result<Vec<&MatchGroup>, Raised> {
    Ok(compare::intents(compare::top(package)?)
        .iter()
        .filter_map(|intent| match &intent.kind {
            Some(intent::Kind::Match(group)) => Some(&**group),
            _ => None,
        })
        .collect())
}

/// A matched group's name: its members joined by "/", in the order of their
/// names' letters and numbers, M9 before M10 (`group_name`).
pub fn group_name(members: &[String]) -> String {
    in_order(members).join("/")
}

/// A matched group's members in the order of their names' letters and
/// numbers, as its name joins them (`group_name`).
pub fn in_order(members: &[String]) -> Vec<String> {
    let mut keyed: Vec<(Vec<signoff_items::NamePart>, &str)> = members
        .iter()
        .map(|m| (signoff_items::natural(m), m.as_str()))
        .collect();
    // Stable, by the key alone, as `sorted` keeps equal keys' order.
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, m)| m.to_string()).collect()
}

/// The geometric properties and their display names, in `GEOMETRY`'s
/// order (ledare/circuit/intents.py).
const GEOMETRY: [(Geometry, &str); 18] = [
    (Geometry::UNIT_DEVICES, "unit devices"),
    (Geometry::GATE_DIRECTION, "gate direction"),
    (Geometry::PROXIMITY, "distance"),
    (Geometry::CURRENT_DIRECTION, "current direction"),
    (Geometry::INTERDIGITATION, "interdigitation"),
    (Geometry::END_DUMMIES, "dummies"),
    (Geometry::EQUAL_DIFFUSION_LENGTHS, "same diffusion lengths"),
    (Geometry::EQUAL_METAL_COVERAGE, "same metal"),
    (Geometry::COMMON_CENTROID, "common centroid"),
    (Geometry::EQUAL_SECOND_MOMENTS, "dispersion"),
    (Geometry::COMPACT_PLACEMENT, "compactness"),
    (Geometry::EQUAL_WELL_EDGES, "same well edges"),
    (Geometry::NO_UNRELATED_CONDUCTORS, "no unrelated conductors"),
    (Geometry::NO_MIM_ABOVE, "no MIM above"),
    (Geometry::NON_MINIMUM_SIZE, "non-minimum size"),
    (Geometry::SAME_WELL, "same well"),
    (Geometry::EQUAL_WIRING, "same wiring"),
    (Geometry::SAME_CONTACT_POSITIONS, "same contact positions"),
];

/// The presets, smallest first, each its properties (intents.py's
/// `PRESETS`): minimal's the first three, the same well and the same
/// contact positions; moderate's those, the five after the first three, no
/// MIM above, the non-minimum size and the same wiring; precise's all.
fn presets() -> [(&'static str, BTreeSet<i32>); 3] {
    let at = |k: usize| GEOMETRY[k].0 as i32;
    let minimal: BTreeSet<i32> = [
        at(0),
        at(1),
        at(2),
        Geometry::SAME_WELL as i32,
        Geometry::SAME_CONTACT_POSITIONS as i32,
    ]
    .into();
    let mut moderate = minimal.clone();
    moderate.extend((3..8).map(at));
    moderate.extend([
        Geometry::NO_MIM_ABOVE as i32,
        Geometry::NON_MINIMUM_SIZE as i32,
        Geometry::EQUAL_WIRING as i32,
    ]);
    let precise: BTreeSet<i32> = GEOMETRY.iter().map(|(g, _)| *g as i32).collect();
    [
        ("minimal", minimal),
        ("moderate", moderate),
        ("precise", precise),
    ]
}

/// A display label of a group's geometric intents (intents.py's
/// `geometric_grade`): the nearest preset that holds them, less those that
/// it leaves out, or "custom".
pub fn geometric_grade(properties: &[i32]) -> String {
    let found: BTreeSet<i32> = properties.iter().copied().collect();
    if found.is_empty() {
        return "custom".to_string();
    }
    let presets = presets();
    let distance = |preset: &BTreeSet<i32>| found.symmetric_difference(preset).count();
    let (label, preset) = presets
        .iter()
        .min_by_key(|(_, preset)| distance(preset))
        .expect("three presets");
    if !found.is_subset(preset) {
        return "custom".to_string();
    }
    let name = |p: i32| {
        GEOMETRY
            .iter()
            .find(|(g, _)| *g as i32 == p)
            .map_or("", |(_, name)| name)
    };
    let left: Vec<&str> = preset.difference(&found).map(|&p| name(p)).collect();
    match left.as_slice() {
        [] => label.to_string(),
        [one] => format!("{label} without {one}"),
        [rest @ .., last] => format!("{label} without {} and {last}", rest.join(", ")),
    }
}

/// The kinds of device whose groups the check compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compared {
    Mosfet,
    Resistor,
    Capacitor,
}

/// The kind of `group`'s members and the members, where each is a device of
/// one kind that the check compares (`_members`).
fn members<'a>(
    group: &MatchGroup,
    devices: &HashMap<&str, &'a Device>,
) -> Option<(Compared, Vec<&'a Device>)> {
    let found: Vec<&Device> = group
        .members
        .iter()
        .filter_map(|m| devices.get(m.as_str()).copied())
        .collect();
    if found.len() != group.members.len() || found.is_empty() {
        return None;
    }
    let kind = match devices::kind(found[0])? {
        Kind::Mosfet => Compared::Mosfet,
        Kind::PdkResistor => Compared::Resistor,
        Kind::PdkCapacitor => Compared::Capacitor,
        Kind::PdkDiode
        | Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs => return None,
    };
    let first = devices::kind(found[0]);
    found
        .iter()
        .all(|m| devices::kind(m) == first)
        .then_some((kind, found))
}

/// The devices of `package`'s top module by their names, the last of a name
/// given twice, as a dict built of them kept it, and none of a module of
/// SPICE text, whose netlist protobuf reads as empty (mirror.py's
/// `{d.name: d for d in _top(package).netlist.devices}`).
fn top_devices(package: &Package) -> Result<HashMap<&str, &Device>, Raised> {
    Ok(match &compare::top(package)?.body {
        Some(Body::Netlist(netlist)) => netlist
            .devices
            .iter()
            .map(|d| (d.name.as_str(), d))
            .collect(),
        _ => HashMap::new(),
    })
}

/// Whether `group` asks for `rule`, one of its explicit electrical intents.
fn asks(group: &MatchGroup, rule: Electrical) -> bool {
    group.electrical.iter().any(|e| e.to_i32() == rule as i32)
}

/// Whether a matched group of `package`'s top module asks for the same
/// drops, which are compared at the block's typical DC state: a group of
/// MOSFETs, resistors or capacitors with an explicit WiringDropMatch intent
/// (mirror.py's `needs_operating_point`).
pub fn needs_operating_point(package: &Package) -> Result<bool, Raised> {
    let devices = top_devices(package)?;
    Ok(groups(package)?.into_iter().any(|group| {
        asks(group, Electrical::WIRING_DROP_MATCH) && members(group, &devices).is_some()
    }))
}

/// Whether a matched group of `package`'s top module may need the spread of
/// two of its units: a group of resistors that asks for the same drops, or
/// of capacitors that asks for any electrical intent. Which units it needs,
/// the comparison finds (mirror.py's `needs_units`).
pub fn needs_units(package: &Package) -> Result<bool, Raised> {
    let devices = top_devices(package)?;
    for group in groups(package)? {
        match members(group, &devices) {
            Some((Compared::Resistor, _)) if asks(group, Electrical::WIRING_DROP_MATCH) => {
                return Ok(true);
            }
            Some((Compared::Capacitor, _)) if !group.electrical.is_empty() => return Ok(true),
            Some((Compared::Mosfet | Compared::Resistor | Compared::Capacitor, _)) | None => {}
        }
    }
    Ok(false)
}

/// A member's MOSFET.
fn mosfet(member: &Device) -> &Mosfet {
    match &member.kind {
        Some(device::Kind::Mosfet(m)) => m,
        _ => unreachable!("a group of MOSFETs"),
    }
}

/// A passive member's ends' nets and its multiplier.
fn passive(member: &Device) -> ((&str, &str), i32) {
    match &member.kind {
        Some(device::Kind::PdkResistor(r)) => ((&r.a, &r.b), r.multiplier),
        Some(device::Kind::PdkCapacitor(c)) => ((&c.a, &c.b), c.multiplier),
        _ => unreachable!("a group of resistors or capacitors"),
    }
}

/// A unit of `member`, a resistor or a capacitor: the same cell and size,
/// of multiplier 1, by the name "unit", its terminals empty (`unit_of`).
pub fn unit_of(member: &Device) -> Device {
    let mut unit = member.clone();
    unit.name = "unit".to_string();
    match &mut unit.kind {
        Some(device::Kind::PdkResistor(r)) => {
            r.multiplier = 1;
            r.a.clear();
            r.b.clear();
            r.body.clear();
        }
        Some(device::Kind::PdkCapacitor(c)) => {
            c.multiplier = 1;
            c.a.clear();
            c.b.clear();
        }
        _ => unreachable!("a unit of a resistor or a capacitor"),
    }
    unit
}

/// Python's true division of two whole numbers, as `1 / units` divides:
/// a ZeroDivisionError of a zero.
fn ratio(n: i64, d: i64) -> Result<f64, Raised> {
    if d == 0 {
        return Err(Raised::new("ZeroDivisionError", "division by zero"));
    }
    Ok(python_format::true_divide(n, d))
}

/// Python's division of a float by a whole number: a ZeroDivisionError of
/// a zero, as `float / int` raises it.
fn per(value: f64, units: i64) -> Result<f64, Raised> {
    per_total(value, i128::from(units))
}

/// `per` of a total of units past 64 bits, which converts to the nearest
/// float, as Python's int does, before it divides.
fn per_total(value: f64, units: i128) -> Result<f64, Raised> {
    if units == 0 {
        return Err(Raised::new("ZeroDivisionError", "float division by zero"));
    }
    Ok(value / units as f64)
}

/// `math.sqrt(x)`: a ValueError of a negative `x`, -inf among them, as
/// Python raises it, where Rust's gives NaN; -0.0 and NaN as they are.
fn sqrt(x: f64) -> Result<f64, Raised> {
    if x < 0.0 {
        return Err(Raised::new("ValueError", "math domain error"));
    }
    Ok(x.sqrt())
}

fn builtin_sum(values: impl IntoIterator<Item = f64>) -> f64 {
    cpython_math::builtin_sum(values).unwrap_or(0.0)
}

/// Python's `max` of two floats.
fn python_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// A Python dict of names: each once, in the order first set, its last
/// value, found in constant time.
struct Dict<'a, V> {
    order: Vec<&'a str>,
    values: HashMap<&'a str, V>,
}

impl<'a, V: Copy> Dict<'a, V> {
    fn new() -> Self {
        Dict {
            order: Vec::new(),
            values: HashMap::new(),
        }
    }

    fn set(&mut self, key: &'a str, value: V) {
        if self.values.insert(key, value).is_none() {
            self.order.push(key);
        }
    }

    fn get(&self, key: &str) -> Option<V> {
        self.values.get(key).copied()
    }

    /// Each key and its value, in the order first set.
    fn items(&self) -> impl Iterator<Item = (&'a str, V)> + '_ {
        self.order.iter().map(|k| (*k, self.values[k]))
    }

    /// Those items whose values `keep`, in their order.
    fn retain(&mut self, keep: impl Fn(V) -> bool) {
        let values = &mut self.values;
        self.order.retain(|k| {
            let kept = keep(values[k]);
            if !kept {
                values.remove(k);
            }
            kept
        });
    }
}

/// NumPy's mean of `values`: its pairwise sum over their count, NaN of
/// none, as `np.mean([])` gives.
fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    signoff_numpy::sum(values) / values.len() as f64
}

/// The nets that the members share: every member's gate, then those that
/// are one of every member's source and drain, sorted; with each member's
/// terminal on each, in the members' order (`_shared`).
fn shared<'a>(members: &[&'a Device]) -> Vec<(&'a str, Dict<'a, &'static str>)> {
    let mut found: Vec<(&str, Dict<'a, &'static str>)> = Vec::new();
    let gates: HashSet<&str> = members.iter().map(|m| mosfet(m).g.as_str()).collect();
    if gates.len() == 1 {
        let gate = mosfet(members[0]).g.as_str();
        let mut labels = Dict::new();
        for m in members {
            labels.set(m.name.as_str(), "g");
        }
        found.push((gate, labels));
    }
    let mut ends: Option<HashSet<&str>> = None;
    for m in members {
        let pair: HashSet<&str> = [mosfet(m).d.as_str(), mosfet(m).s.as_str()].into();
        ends = Some(match ends {
            None => pair,
            Some(so_far) => so_far.intersection(&pair).copied().collect(),
        });
    }
    let taken: HashSet<&str> = found.iter().map(|(net, _)| *net).collect();
    let mut nets: Vec<&str> = ends
        .unwrap_or_default()
        .into_iter()
        .filter(|net| !taken.contains(net))
        .collect();
    nets.sort_unstable();
    for net in nets {
        let mut labels = Dict::new();
        for m in members {
            labels.set(m.name.as_str(), if mosfet(m).s == net { "s" } else { "d" });
        }
        found.push((net, labels));
    }
    found
}

/// A member's terminal label on a net, by its name.
fn label_of(labels: &Dict<'_, &'static str>, name: &str) -> &'static str {
    labels.get(name).expect("every member has a label")
}

/// The net of `member`'s drain, as the coupling compares it on a net where
/// its terminal is `label` (`_drain`).
fn drain<'a>(member: &'a Device, label: &str, sources: &HashSet<&str>) -> &'a str {
    let (d, s) = (mosfet(member).d.as_str(), mosfet(member).s.as_str());
    match label {
        "s" => d,
        "d" => s,
        _ if sources.contains(d) && !sources.contains(s) => s,
        _ => d,
    }
}

/// Why a passive group isn't compared where two of its units' samples
/// don't spread (`_unspread`).
fn unspread(unit: &PassiveUnit) -> String {
    let dealt = if unit.resting.is_empty() {
        String::new()
    } else {
        format!(" ({})", unit.resting)
    };
    format!(
        "two of its units' Monte Carlo samples don't spread{dealt}: nothing to hold its wiring to a fraction of"
    )
}

/// Attributed schematic device terminals and identical card count sharing their
/// combined current (`amperes / copies`) for one extracted card terminal on a net.
struct TerminalAllocation {
    members: Vec<(String, &'static str)>,
    copies: usize,
}

/// A terminal on a net of the extracted netlist: the schematic device's
/// name, `M1a+M1b` for devices in parallel, its representative label, its
/// attributed schematic device(s) and share of their current (or the reason
/// attribution failed, raised when drops solve this net), and its node.
struct OnNet {
    name: String,
    label: &'static str,
    allocation: Result<TerminalAllocation, Rc<str>>,
    node: String,
}

/// What the comparison of a package's groups reads, once (the setup of
/// `compare_groups`).
struct Context<'a> {
    package: &'a Package,
    devices: HashMap<&'a str, &'a Device>,
    ports: HashSet<&'a str>,
    mirrors: Mirrors,
    terminals: HashMap<String, Vec<OnNet>>,
    net_errors: HashMap<String, Rc<str>>,
    capacitances: HashMap<BTreeSet<String>, f64>,
    networks: HashMap<String, Vec<Resistor>>,
    calibrated: &'a Calibrated,
}

impl Context<'_> {
    /// The capacitance between `a` and `b`, in fF; 0 where there is none.
    fn capacitance(&self, a: &str, b: &str) -> f64 {
        let pair: BTreeSet<String> = [a.to_string(), b.to_string()].into();
        self.capacitances.get(&pair).copied().unwrap_or(0.0)
    }

    /// Whether the pairs' comparison compares the capacitances between the
    /// two net pairs of members `a` and `b` (`covered`).
    fn covered(&self, a: &str, b: &str, pair: [&str; 2], image: [&str; 2]) -> Result<bool, Raised> {
        let Some(mirrored) = self
            .mirrors
            .through(&[pair[0], pair[1], image[0], image[1]])
        else {
            return Ok(false);
        };
        Ok(mirrored.devices.get(a).is_some_and(|m| m == b)
            && compare::required(self.package, Quantity::Capacitance, &pair, &image)?)
    }

    /// The terminals on `net` and each one's node's potential, in volts,
    /// with every device's current at `at` flowing into the net at its
    /// terminals and out at its pin, or, on a net without one, at its first
    /// node (`potentials`).
    fn potentials(
        &self,
        net: &str,
        at: &OperatingPoint,
    ) -> Result<(&[OnNet], HashMap<String, f64>), Raised> {
        if let Some(why) = self.net_errors.get(net) {
            return Err(Raised::new(MIRROR_ERROR, format!("{net}: {why}")));
        }
        let on_net = self
            .terminals
            .get(net)
            .filter(|on| !on.is_empty())
            .ok_or_else(|| {
                Raised::new(
                    MIRROR_ERROR,
                    format!("{net} has no terminals in the extracted netlist"),
                )
            })?;
        // The current into the net at each node, in the order first met:
        // what the devices' terminals there draw, each card taking an equal
        // share of its own attributed schematic device(s)' simulated current.
        let mut injected: Vec<(&str, f64)> = Vec::new();
        let mut at_node: HashMap<&str, usize> = HashMap::new();
        for terminal in on_net {
            let allocated = match &terminal.allocation {
                Ok(allocated) => allocated,
                Err(why) => return Err(Raised::new(MIRROR_ERROR, format!("{net}: {why}"))),
            };
            let amperes = builtin_sum(allocated.members.iter().map(|(device, label)| {
                at.currents
                    .get(device)
                    .and_then(|terminals| terminals.get(*label))
                    .copied()
                    .unwrap_or(0.0)
            }));
            let k = *at_node.entry(terminal.node.as_str()).or_insert_with(|| {
                injected.push((terminal.node.as_str(), 0.0));
                injected.len() - 1
            });
            injected[k].1 -= amperes / allocated.copies as f64;
        }
        let reference = if self.ports.contains(net) {
            net
        } else {
            on_net[0].node.as_str()
        };
        let none = Vec::new();
        let volts = networks::potentials(
            net,
            self.networks.get(net).unwrap_or(&none),
            reference,
            &injected,
        )?;
        let found = injected
            .iter()
            .zip(volts)
            .map(|(&(node, _), v)| (node.to_string(), v))
            .collect();
        Ok((on_net, found))
    }
}

/// The mean potential of `member`'s terminal `label` on `net`, over its
/// copies (`mean`).
fn mean_of(
    on_net: &[OnNet],
    at: &HashMap<String, f64>,
    net: &str,
    member: &str,
    label: &str,
) -> Result<f64, Raised> {
    let values: Vec<f64> = on_net
        .iter()
        .filter(|terminal| terminal.name == member && terminal.label == label)
        .map(|terminal| at[&terminal.node])
        .collect();
    if values.is_empty() {
        return Err(Raised::new(
            MIRROR_ERROR,
            format!("{member} has no terminal on {net} in the extracted netlist"),
        ));
    }
    Ok(mean(&values))
}

/// Each member's unit fingers, by its name (`units`).
fn named_units<'a>(members: &[&'a Device]) -> Dict<'a, i64> {
    let mut out = Dict::new();
    for m in members {
        out.set(
            m.name.as_str(),
            i64::from(mosfet(m).fingers) * i64::from(mosfet(m).multiplier),
        );
    }
    out
}

/// Each pair of `items`, in order, as `itertools.combinations(items, 2)`.
fn combinations<T: Copy>(items: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    (0..items.len()).flat_map(move |i| (i + 1..items.len()).map(move |j| (items[i], items[j])))
}

/// The same drops of a group of MOSFETs (`drops`).
fn drops(cx: &Context<'_>, members: &[&Device]) -> Result<RuleComparison, Raised> {
    let Some(operating) = &cx.calibrated.operating else {
        return Ok(RuleComparison::unchecked(
            DROPS,
            cx.calibrated.without.clone(),
        ));
    };
    let units = named_units(members);
    let drawn = builtin_sum(members.iter().map(|m| {
        operating
            .currents
            .get(&m.name)
            .and_then(|t| t.get("d"))
            .copied()
            .unwrap_or(0.0)
            .abs()
    }));
    // The units' total as Python's ints sum it, past 64 bits where every
    // member's fingers and multiplier are near 2^31.
    let total: i128 = units.items().map(|(_, u)| i128::from(u)).sum();
    let current = per_total(drawn, total)?;
    if current < OFF_AMPERES {
        return Ok(RuleComparison::unchecked(
            DROPS,
            format!(
                "the members carry {} A per finger at the operating point, less than 1 nA: they are off",
                python_format::format_general(current, 3)
            ),
        ));
    }
    let first = mosfet(members[0]);
    let unit = Mosfet {
        cell: first.cell.clone(),
        device_class: first.device_class.clone(),
        polarity: first.polarity,
        finger_width_nm: first.finger_width_nm,
        length_nm: first.length_nm,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    let sigma = operating.unit_sigma(&unit, current)?;
    let mut comparisons = Vec::new();
    let names: Vec<&str> = members.iter().map(|m| m.name.as_str()).collect();
    for (net, labels) in shared(members) {
        let (on_net, at) = cx.potentials(net, operating)?;
        let mut means: HashMap<&str, f64> = HashMap::new();
        for m in members {
            let found = mean_of(on_net, &at, net, &m.name, label_of(&labels, &m.name))?;
            means.insert(m.name.as_str(), found);
        }
        for (a, b) in combinations(&names) {
            let (ua, ub) = (units.get(a).unwrap_or(0), units.get(b).unwrap_or(0));
            let spread = sqrt((ratio(1, ua)? + ratio(1, ub)?) / 2.0)?;
            comparisons.push(MemberComparison {
                net: net.to_string(),
                member: a.to_string(),
                value: means[a],
                other: b.to_string(),
                other_value: means[b],
                limit: MISMATCH_FRACTION * sigma * spread,
                unit: "V",
            });
        }
    }
    Ok(RuleComparison {
        comparisons,
        finger_current: current,
        unit_sigma: sigma,
        ..RuleComparison::of(DROPS)
    })
}

/// The same coupling of a group of MOSFETs (`coupling`).
fn coupling(cx: &Context<'_>, members: &[&Device]) -> Result<RuleComparison, Raised> {
    let shared = shared(members);
    let nets: HashSet<&str> = shared.iter().map(|(net, _)| *net).collect();
    let sources: HashSet<&str> = shared
        .iter()
        .filter(|(_, labels)| !labels.items().any(|(_, l)| l == "g"))
        .map(|(net, _)| *net)
        .collect();
    let (absolute, relative) = CAPACITANCE_TOLERANCE;
    let mut comparisons = Vec::new();
    let mut covered = 0;
    for (net, labels) in &shared {
        // Each member's drain, but a diode's, on the gates' net, which every
        // member shares; a name once, its last, as a dict kept them.
        let mut drains: Dict<'_, &str> = Dict::new();
        for m in members {
            let found = drain(m, label_of(labels, &m.name), &sources);
            if !nets.contains(found) {
                drains.set(m.name.as_str(), found);
            }
        }
        let mut values: Vec<(&str, f64)> = Vec::new();
        for (name, found) in drains.items() {
            let fet = mosfet(cx.devices[name]);
            let units = i64::from(fet.fingers) * i64::from(fet.multiplier);
            values.push((name, per(cx.capacitance(found, net), units)?));
        }
        let drain_of = |name: &str| drains.get(name).unwrap_or("");
        for ((a, va), (b, vb)) in combinations(&values) {
            if cx.covered(a, b, [net, drain_of(a)], [net, drain_of(b)])? {
                covered += 1;
                continue;
            }
            comparisons.push(MemberComparison {
                net: net.to_string(),
                member: a.to_string(),
                value: va,
                other: b.to_string(),
                other_value: vb,
                limit: absolute + relative * python_max(va, vb),
                unit: "fF",
            });
        }
    }
    Ok(RuleComparison {
        comparisons,
        covered,
        ..RuleComparison::of(COUPLING)
    })
}

/// The spread of two units of a passive group's members, or why it can't
/// be had: no units measured, or units that don't spread.
fn spread_of(
    cx: &Context<'_>,
    members: &[&Device],
    rule: &'static str,
) -> Result<Result<PassiveUnit, RuleComparison>, Raised> {
    let Some(units): Option<&Units> = cx.calibrated.units.as_ref() else {
        return Ok(Err(RuleComparison::unchecked(rule, NO_UNITS)));
    };
    let unit = units.of(&unit_of(members[0]))?;
    if unit.spread == 0.0 {
        return Ok(Err(RuleComparison::unchecked(rule, unspread(&unit))));
    }
    Ok(Ok(unit))
}

/// The share of a passive's drop, `across`, that its wiring takes, of its
/// ends' potentials `a` and `b`: x86's NaN of two infinite potentials, or of
/// an infinite drop over an infinite one, which finite readings can
/// overflow to, on every CPU (signoff_numpy; commit 6873e8e68).
fn share(a: f64, b: f64, across: f64) -> f64 {
    signoff_numpy::divide(signoff_numpy::subtract(a, b), across)
}

/// The same drops of a group of resistors or capacitors (`passive_drops`).
fn passive_drops(cx: &Context<'_>, members: &[&Device]) -> Result<RuleComparison, Raised> {
    let Some(operating) = &cx.calibrated.operating else {
        return Ok(RuleComparison::unchecked(
            DROPS,
            cx.calibrated.without.clone(),
        ));
    };
    let (end_a, end_b) = ("a", "b");
    let mut across: Dict<'_, f64> = Dict::new();
    for m in members {
        let voltages = operating.voltages.get(&m.name);
        let (Some(va), Some(vb)) = (
            voltages.and_then(|v| v.get(end_a)),
            voltages.and_then(|v| v.get(end_b)),
        ) else {
            return Err(Raised::new(
                MIRROR_ERROR,
                format!("the operating point gives no voltage of {}'s ends", m.name),
            ));
        };
        across.set(m.name.as_str(), signoff_numpy::subtract(*va, *vb));
    }
    let across_of = |name: &str| across.get(name).unwrap_or(0.0);
    if let Some(off) = members
        .iter()
        .find(|m| across_of(&m.name).abs() < OFF_VOLTS)
    {
        return Ok(RuleComparison::unchecked(
            DROPS,
            format!(
                "{}'s ends are {} V apart at the operating point, less than 1 mV: the share of it that its wiring takes is of nothing",
                off.name,
                python_format::format_general(across_of(&off.name).abs(), 3)
            ),
        ));
    }
    let unit = match spread_of(cx, members, DROPS)? {
        Ok(unit) => unit,
        Err(unchecked) => return Ok(unchecked),
    };
    let names_of: HashSet<&str> = members.iter().map(|m| m.name.as_str()).collect();
    let mut nets: Vec<&str> = members
        .iter()
        .flat_map(|m| {
            let (ends, _) = passive(m);
            [ends.0, ends.1]
        })
        .collect::<BTreeSet<&str>>()
        .into_iter()
        .collect();
    nets.sort_unstable();
    // Each end's potential, from its net's pin; on a net without one, from
    // the mean of what else connects to it, or of the group's ends alone.
    let mut on: HashMap<&str, &[OnNet]> = HashMap::new();
    let mut at: HashMap<&str, HashMap<String, f64>> = HashMap::new();
    for net in nets {
        let (on_net, mut found) = cx.potentials(net, operating)?;
        if !cx.ports.contains(net) {
            let others: Vec<f64> = on_net
                .iter()
                .filter(|terminal| {
                    !names_of.contains(terminal.name.as_str())
                        || (terminal.label != end_a && terminal.label != end_b)
                })
                .map(|terminal| found[&terminal.node])
                .collect();
            let group: Vec<f64> = on_net
                .iter()
                .filter(|terminal| names_of.contains(terminal.name.as_str()))
                .map(|terminal| found[&terminal.node])
                .collect();
            let middle = mean(if others.is_empty() { &group } else { &others });
            for value in found.values_mut() {
                *value = signoff_numpy::subtract(*value, middle);
            }
        }
        on.insert(net, on_net);
        at.insert(net, found);
    }
    let potential = |m: &Device, end: usize| -> Result<f64, Raised> {
        let (ends, _) = passive(m);
        let net = if end == 0 { ends.0 } else { ends.1 };
        mean_of(
            on[net],
            &at[net],
            net,
            &m.name,
            if end == 0 { end_a } else { end_b },
        )
    };
    let mut shares: Dict<'_, f64> = Dict::new();
    for m in members {
        let share = share(potential(m, 0)?, potential(m, 1)?, across_of(&m.name));
        shares.set(m.name.as_str(), share);
    }
    let share_of = |name: &str| shares.get(name).unwrap_or(0.0);
    let mut comparisons = Vec::new();
    for (a, b) in combinations(members) {
        let (na, nb) = (i64::from(passive(a).1), i64::from(passive(b).1));
        let spread = sqrt((ratio(1, na)? + ratio(1, nb)?) / 2.0)?;
        comparisons.push(MemberComparison {
            net: String::new(),
            member: a.name.clone(),
            value: share_of(&a.name),
            other: b.name.clone(),
            other_value: share_of(&b.name),
            limit: MISMATCH_FRACTION * unit.spread * spread,
            unit: "",
        });
    }
    Ok(RuleComparison {
        comparisons,
        unit_spread: unit.spread,
        resting: unit.resting.clone(),
        passive: true,
        ..RuleComparison::of(DROPS)
    })
}

/// The same coupling of a group of resistors or capacitors
/// (`passive_coupling`).
fn passive_coupling(
    cx: &Context<'_>,
    kind: Compared,
    members: &[&Device],
) -> Result<RuleComparison, Raised> {
    let mut ends: Dict<'_, (&str, &str)> = Dict::new();
    for m in members {
        ends.set(m.name.as_str(), passive(m).0);
    }
    let ends_of = |name: &str| ends.get(name).expect("a member");
    let mut shared: Option<HashSet<&str>> = None;
    for (_, (a, b)) in ends.items() {
        let pair: HashSet<&str> = [a, b].into();
        shared = Some(match shared {
            None => pair,
            Some(so_far) => so_far.intersection(&pair).copied().collect(),
        });
    }
    let shared = shared.unwrap_or_default();
    let mut sorted: Vec<&str> = shared.iter().copied().collect();
    sorted.sort_unstable();
    // On each net that the members all share, each member by its other end,
    // unless that is on such a net too: the pairs to compare are each two of
    // a net's, found before the units' spread is asked for, as Python's
    // list of them was, and walked after it, never held whole.
    let mut others_of: Vec<(&str, Dict<'_, &str>)> = Vec::new();
    for net in sorted {
        let mut others: Dict<'_, &str> = Dict::new();
        for m in members {
            let (a, b) = ends_of(&m.name);
            let other = [a, b].into_iter().find(|end| *end != net).unwrap_or(net);
            others.set(m.name.as_str(), other);
        }
        others.retain(|end| !shared.contains(end));
        others_of.push((net, others));
    }
    let any_pair = others_of.iter().any(|(_, others)| others.order.len() >= 2);
    let mut unit: Option<PassiveUnit> = None;
    if kind == Compared::Capacitor && any_pair {
        match spread_of(cx, members, COUPLING)? {
            Ok(found) => unit = Some(found),
            Err(unchecked) => {
                return Ok(RuleComparison {
                    passive: false,
                    ..unchecked
                });
            }
        }
    }
    let (absolute, relative) = CAPACITANCE_TOLERANCE;
    let mut comparisons = Vec::new();
    let mut covered = 0;
    let pairs = others_of.iter().flat_map(|(net, others)| {
        combinations(&others.order).map(move |(a, b)| (*net, a, b, others))
    });
    for (net, a, b, others) in pairs {
        let other_of = |name: &str| others.get(name).unwrap_or("");
        let totals = [
            cx.capacitance(other_of(a), net),
            cx.capacitance(other_of(b), net),
        ];
        let (n_a, n_b) = (
            i64::from(passive(cx.devices[a]).1),
            i64::from(passive(cx.devices[b]).1),
        );
        let values = (per(totals[0], n_a)?, per(totals[1], n_b)?);
        let limit = match &unit {
            None => absolute + relative * python_max(values.0, values.1),
            Some(unit) => {
                let spread = sqrt((ratio(1, n_a)? + ratio(1, n_b)?) / 2.0)?;
                MISMATCH_FRACTION * unit.spread * unit.value / 1e-15 * spread
            }
        };
        if cx.covered(a, b, [net, other_of(a)], [net, other_of(b)])?
            && per(
                absolute + relative * python_max(totals[0], totals[1]),
                n_a.min(n_b),
            )? <= limit
        {
            covered += 1;
            continue;
        }
        comparisons.push(MemberComparison {
            net: net.to_string(),
            member: a.to_string(),
            value: values.0,
            other: b.to_string(),
            other_value: values.1,
            limit,
            unit: "fF",
        });
    }
    Ok(RuleComparison {
        comparisons,
        covered,
        unit_spread: unit.as_ref().map_or(0.0, |u| u.spread),
        resting: unit.as_ref().map_or(String::new(), |u| u.resting.clone()),
        passive: true,
        ..RuleComparison::of(COUPLING)
    })
}

/// Compares the members of each matched group of `package`'s top module by
/// its explicit electrical intents, in the extracted netlist's `cards`, on
/// the nets that they share, at the readings' calibration `calibrated`,
/// reading the extracted passives' sizes of `sizes`, the extraction's typed
/// result's, and cell mappings from `pdk`.
pub fn compare_groups(
    cards: &[Card<'_>],
    package: &Package,
    pdk: &Pdk,
    sizes: &Sizes,
    calibrated: &Calibrated,
) -> Result<Vec<GroupComparison>, Raised> {
    let found = groups(package)?;
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let top = compare::top(package)?;
    let (devices, instances): (HashMap<&str, &Device>, HashSet<&str>) = match &top.body {
        Some(Body::Netlist(netlist)) => (
            netlist
                .devices
                .iter()
                .map(|d| (d.name.as_str(), d))
                .collect(),
            netlist.instances.iter().map(|i| i.name.as_str()).collect(),
        ),
        _ => (HashMap::new(), HashSet::new()),
    };
    let ports: HashSet<&str> = top.ports.iter().map(|p| p.name.as_str()).collect();
    let mirrors = Mirrors::of(package)?;
    let known = names::flat_nets(package)?;
    let sizing = Sizing::of(pdk, sizes);
    let extracted = compare::extracted_cards(cards, package, &sizing.extracted_cells)?;
    let allocated = allocation::allocate_cards(&extracted, package, &sizing)?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut order: Vec<String> = Vec::new();
    let mut terminals: HashMap<String, Vec<OnNet>> = HashMap::new();
    for (card, card_alloc) in extracted.into_iter().zip(allocated.cards) {
        if seen.insert(card.name.clone()) {
            order.push(card.name.clone());
        }
        for terminal in card.terminals {
            let allocation = match &card_alloc {
                Ok(alloc) => {
                    let members = terminal
                        .members
                        .into_iter()
                        .filter(|(device, _)| alloc.members.contains(device))
                        .collect();
                    Ok(TerminalAllocation {
                        members,
                        copies: alloc.copies,
                    })
                }
                Err(why) => Err(Rc::clone(why)),
            };
            terminals.entry(terminal.net).or_default().push(OnNet {
                name: card.name.clone(),
                label: terminal.label,
                allocation,
                node: terminal.node,
            });
        }
    }
    let capacitances: HashMap<BTreeSet<String>, f64> = parasitics::capacitances(cards, &known)?
        .into_iter()
        .map(|(pair, farads)| (pair, farads / 1e-15))
        .collect();
    let networks = networks::networks(cards, &known)?;
    let cx = Context {
        package,
        devices,
        ports,
        mirrors,
        terminals,
        net_errors: allocated.net_errors,
        capacitances,
        networks,
        calibrated,
    };
    let mut results = Vec::new();
    for group in found {
        let ordered = in_order(&group.members);
        let label = ordered.join("/");
        let geometry: Vec<i32> = group.geometry.iter().map(|g| g.to_i32()).collect();
        let level = geometric_grade(&geometry);
        let electrical: HashSet<i32> = group.electrical.iter().map(|e| e.to_i32()).collect();
        let result = |rules: Vec<RuleComparison>, why: String| GroupComparison {
            group: label.clone(),
            members: ordered.clone(),
            level: level.clone(),
            rules,
            not_checked: why,
        };
        if electrical.is_empty() {
            results.push(result(Vec::new(), String::new()));
            continue;
        }
        let Some((kind, members)) = members(group, &cx.devices) else {
            let first = group
                .members
                .first()
                .ok_or_else(|| Raised::new("IndexError", "list index out of range"))?;
            let what = if instances.contains(first.as_str()) {
                "instances"
            } else {
                "parts"
            };
            results.push(result(
                Vec::new(),
                format!("groups of {what} aren't compared yet"),
            ));
            continue;
        };
        let wanted: HashSet<&str> = group.members.iter().map(String::as_str).collect();
        let mut parallel: Vec<&String> = order
            .iter()
            .filter(|name| name.contains('+') && name.split('+').any(|n| wanted.contains(n)))
            .collect();
        parallel.sort();
        if let Some(first) = parallel.first() {
            results.push(result(
                Vec::new(),
                format!(
                    "{} are in parallel, on the same nets, which the extracted netlist can't tell apart",
                    first.replace('+', " and ")
                ),
            ));
            continue;
        }
        let mut rules = Vec::new();
        if electrical.contains(&(Electrical::WIRING_DROP_MATCH as i32)) {
            rules.push(match kind {
                Compared::Mosfet => drops(&cx, &members)?,
                Compared::Resistor | Compared::Capacitor => passive_drops(&cx, &members)?,
            });
        }
        if electrical.contains(&(Electrical::EQUAL_COUPLING_PER_UNIT as i32)) {
            rules.push(match kind {
                Compared::Mosfet => coupling(&cx, &members)?,
                Compared::Resistor | Compared::Capacitor => passive_coupling(&cx, kind, &members)?,
            });
        }
        results.push(result(rules, String::new()));
    }
    Ok(results)
}
