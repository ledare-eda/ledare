// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's comparison of matched groups (`compare_groups`):
//! each matched group of the top module, member with
//! member, by its explicit electrical intents, on the nets that its members
//! share. MOSFETs' drops (their terminals' mean potentials, with every
//! device's current at the operating point flowing into the net) and
//! coupling (each electrical element's drain's capacitance to the net, per
//! unit finger); resistors' and capacitors' drops (the share of each
//! member's voltage that its wiring takes) and coupling (each element's
//! other end's capacitance to the net, per unit). A member's drops are at
//! the cards that it owns (`allocation::Owner`), and the members on the same
//! two nets are one element. See mirror.py's docstring for what each rule
//! means and why its limits are what they are.
//!
//! Every name, count, order, limit's expression and refusal is the one that
//! mirror.py's comparison of the groups gave, which this crate replaced
//! (proposals/done/layout_in_rust.md, step 16h); the potentials are solved
//! (`networks`), on sign-off's sparse LU, and their means are NumPy's
//! (`signoff_numpy::sum`).

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use circuit::devices::{self, Kind};
use circuit::electrical::Comparison as Quantity;
use circuit_rust_proto::ledare::{
    Device, MatchGroup, Mosfet, Package, device, intent, match_group::Electrical, module::Body,
};
use pdk_rust_proto::ledare::Pdk;

use crate::Raised;
use crate::allocation::{self, Evidence, Owner, Sizing, Unowned};
use crate::calibration::{Calibrated, OperatingPoint, PassiveUnit, Units};
use crate::cards::Card;
use crate::compare::{self, MirroredCapacitances, Mirrors};
use crate::networks::{self, MIRROR_ERROR, Resistor};
use crate::parasitics;
use net_names as names;

#[cfg(test)]
#[path = "groups_tests.rs"]
pub(crate) mod tests;

/// The rules' names, as reports and known violations name them
/// (mirror_rules.py's), their properties' words in the crate
/// `match_properties`.
pub const DROPS: &str = match_properties::electrical(Electrical::WIRING_DROP_MATCH).word;
pub const COUPLING: &str = match_properties::electrical(Electrical::EQUAL_COUPLING_PER_UNIT).word;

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

/// A side of a comparison: a member, or the members of a group's
/// electrical element (`Element`), by their names, in the order of their
/// names' letters and numbers (`circuit::names::in_order`).
#[derive(Clone, Debug, PartialEq)]
pub struct Side(pub Vec<String>);

impl Side {
    /// A side of the member `name` alone.
    pub fn one(name: &str) -> Side {
        Side(vec![name.to_string()])
    }

    /// Its name in the report: a member's, "C6", or an element's of several
    /// members, "{C7_0+C7_2}" (`signoff_items::element`).
    pub fn label(&self) -> String {
        signoff_items::element(&self.0)
    }
}

/// Two members of a matched group compared on a net that they share, or
/// two of its electrical elements (`MemberComparison`).
#[derive(Clone, Debug, PartialEq)]
pub struct MemberComparison {
    pub net: String,
    pub member: Side,
    pub value: f64,
    pub other: Side,
    pub other_value: f64,
    pub limit: f64,
    /// "V" for the drops, "fF" for the coupling, "" for a passive's shares.
    pub unit: &'static str,
}

impl MemberComparison {
    /// Each side's members as the report lists them
    /// (`MemberComparison.member_devices`, `other_devices`): both where
    /// either side is an element of several members, none where each is
    /// one, whose label is its name.
    pub fn devices(&self) -> (Vec<String>, Vec<String>) {
        if self.member.0.len() == 1 && self.other.0.len() == 1 {
            return (Vec::new(), Vec::new());
        }
        (self.member.0.clone(), self.other.0.clone())
    }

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

/// A display label of a group's geometric intents (intents.py's
/// `geometric_grade`), the crate `match_properties`': the nearest preset
/// that holds them, less those that it leaves out, or "custom".
pub fn geometric_grade(properties: &[i32]) -> String {
    match_properties::grade(properties)
}

/// The kinds of device whose groups the check compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Compared {
    Mosfet,
    Resistor,
    Capacitor,
}

impl Compared {
    /// The kind that the check compares of a device of `kind`, if any.
    fn of(kind: Kind) -> Option<Compared> {
        match kind {
            Kind::Mosfet => Some(Compared::Mosfet),
            Kind::PdkResistor => Some(Compared::Resistor),
            Kind::PdkCapacitor => Some(Compared::Capacitor),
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
    let kind = Compared::of(devices::kind(found[0])?)?;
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
        | None => unreachable!("a group of resistors or capacitors"),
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
        | None => unreachable!("a unit of a resistor or a capacitor"),
    }
    unit
}

/// Python's true division of two whole numbers, as `1 / units` divides:
/// a ZeroDivisionError of a zero.
fn ratio(n: i128, d: i128) -> Result<f64, Raised> {
    if d == 0 {
        return Err(Raised::new("ZeroDivisionError", "division by zero"));
    }
    Ok(python_format::true_divide_wide(n, d))
}

/// Python's division of a float by a whole number, which converts to the
/// nearest float before it divides: a ZeroDivisionError of a zero, as
/// `float / int` raises it.
fn per(value: f64, units: i128) -> Result<f64, Raised> {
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
/// combined current (`amperes / copies`) for one extracted card terminal on a net,
/// and whose terminal it is: its card's owner's (`allocation::Owner`), by its
/// flat name, with that device's own label on this pin; none of diodes' cards
/// in parallel; or why its sub-pool's cards aren't told apart, a MOSFET's of
/// which has no `members`, as whose current it takes isn't known.
struct TerminalAllocation {
    members: Vec<(String, &'static str)>,
    copies: usize,
    owner: Result<Option<(String, &'static str)>, Rc<Unowned>>,
}

/// A terminal on a net of the extracted netlist: its attributed schematic
/// device(s) and share of their current, whose terminal it is, and its node.
/// A card whose attribution failed has none, its reason the error of each
/// net that it is on (`Context::net_errors`).
struct OnNet {
    allocation: TerminalAllocation,
    node: String,
}

impl OnNet {
    /// Its owner's flat name and label, where its card has one.
    fn owner(&self) -> Option<(&str, &str)> {
        match &self.allocation.owner {
            Ok(Some((device, label))) => Some((device, label)),
            Ok(None) | Err(_) => None,
        }
    }
}

/// What the comparison of a package's groups reads, once (the setup of
/// `compare_groups`).
struct Context<'a> {
    package: &'a Package,
    devices: HashMap<&'a str, &'a Device>,
    ports: HashSet<&'a str>,
    mirrors: &'a Mirrors,
    terminals: HashMap<String, Vec<OnNet>>,
    /// Why a net can't be solved: a parallel passive group, or a MOSFET in
    /// parallel, of no extracted card on it, or the attribution of a card on
    /// it that failed, the first of each net's.
    net_errors: HashMap<String, Rc<str>>,
    capacitances: HashMap<BTreeSet<String>, f64>,
    networks: HashMap<String, Vec<Resistor>>,
    calibrated: &'a Calibrated,
    beside: Beside,
    /// What only an element of several members asks for, found the first
    /// time that one does.
    compared_pairs: OnceCell<BTreeSet<MirroredCapacitances>>,
}

/// What a device is in parallel with another by: its kind, and its two ends'
/// flat nets, either way round, a MOSFET's source and drain, and its gate's.
type Across = (Compared, BTreeSet<String>, String);

/// The MOSFETs, the resistors and the capacitors of the flat schematic, the
/// top module's and its placed blocks', each by its path ("C9", "X1/C1"), by
/// what they are across, in the walk's order
/// (`net_names::schematic_devices_with_paths`).
type Beside = HashMap<Across, Vec<String>>;

/// What a device of `message`'s kind on `nets` is across, where the check
/// compares its kind.
fn across(message: &Device, nets: &[String]) -> Option<Across> {
    let kind = Compared::of(devices::kind(message)?)?;
    let (a, b, gate) = match (kind, nets) {
        (Compared::Mosfet, [d, g, s, ..]) => (d, s, g.clone()),
        (Compared::Resistor | Compared::Capacitor, [a, b, ..]) => (a, b, String::new()),
        (Compared::Mosfet | Compared::Resistor | Compared::Capacitor, _) => return None,
    };
    Some((kind, [a.clone(), b.clone()].into(), gate))
}

/// The devices of `schematic`, the flat schematic's walk (`Beside`).
fn beside(schematic: &[names::SchematicDevice<'_>]) -> Beside {
    let mut found = Beside::new();
    for device in schematic {
        if let Some(across) = across(device.message, &device.device.nets) {
            found.entry(across).or_default().push(device.path.clone());
        }
    }
    found
}

impl Context<'_> {
    /// The capacitances that the pairs compare with their mirror images'
    /// (`compare::compared_capacitances`), found the first time that an
    /// element of several members asks.
    fn compared_pairs(&self) -> Result<&BTreeSet<MirroredCapacitances>, Raised> {
        if let Some(found) = self.compared_pairs.get() {
            return Ok(found);
        }
        let found = compare::compared_capacitances(self.package, self.mirrors, &self.capacitances)?;
        Ok(self.compared_pairs.get_or_init(|| found))
    }

    /// The capacitance between `a` and `b`, in fF; 0 where there is none.
    fn capacitance(&self, a: &str, b: &str) -> f64 {
        let pair: BTreeSet<String> = [a.to_string(), b.to_string()].into();
        self.capacitances.get(&pair).copied().unwrap_or(0.0)
    }

    /// Whether the pairs' comparison compares the capacitances between the
    /// two net pairs of sides `a` and `b` (`covered`): where the mirror
    /// images of `a`'s members are `b`'s, one each; of two members, where an
    /// explicit intent asks for the comparison, as it did; of an element of
    /// several members, where the pairs' own selection compares the two
    /// capacitances (`compare::compared_capacitances`), which also asks for
    /// a card of either in the extracted netlist. The nets' images are their
    /// devices' (`symmetry::partial`), so those of `pair` are `image`.
    fn covered(
        &self,
        a: &Side,
        b: &Side,
        pair: [&str; 2],
        image: [&str; 2],
    ) -> Result<bool, Raised> {
        let Some(mirrored) = self
            .mirrors
            .through(&[pair[0], pair[1], image[0], image[1]])
        else {
            return Ok(false);
        };
        let images: HashSet<&str> = (a.0.iter())
            .filter_map(|m| mirrored.devices.get(m).map(String::as_str))
            .collect();
        let onto = images.len() == a.0.len()
            && b.0.len() == a.0.len()
            && b.0.iter().all(|m| images.contains(m.as_str()));
        if !onto {
            return Ok(false);
        }
        if a.0.len() == 1 {
            return compare::required(self.package, Quantity::Capacitance, &pair, &image);
        }
        let [first, second]: [BTreeSet<String>; 2] =
            [pair, image].map(|nets| nets.iter().map(|net| net.to_string()).collect());
        let canonical = if second < first {
            (second, first)
        } else {
            (first, second)
        };
        Ok(self.compared_pairs()?.contains(&canonical))
    }

    /// Why the coupling of a group whose members are `members` can't be
    /// compared, of its `elements` on each net that its members share: each
    /// element compared with another that a device of its kind is in
    /// parallel with, on its two nets, a MOSFET's gate too, outside the
    /// group, a placed block's too, whatever its cell, size, body or way
    /// round, and those devices; the capacitance between the nets is then of
    /// their units too, which the element's alone can't divide. None where
    /// every such element is whole.
    fn partial(
        &self,
        members: &[&Device],
        elements: &[(&str, Vec<Element<'_>>)],
    ) -> Option<String> {
        let names: HashSet<&str> = members.iter().map(|m| m.name.as_str()).collect();
        let mut found = Vec::new();
        let compared = (elements.iter())
            .filter(|(_, of)| of.len() >= 2)
            .flat_map(|(net, of)| of.iter().map(move |e| (*net, e)));
        for (net, element) in compared {
            let mut outside: Vec<String> = Vec::new();
            for member in &element.members {
                let across = across(member, &nets_of(member));
                let on = across.and_then(|across| self.beside.get(&across));
                for path in on.into_iter().flatten() {
                    if !names.contains(path.as_str()) && !outside.contains(path) {
                        outside.push(path.clone());
                    }
                }
            }
            if outside.is_empty() {
                continue;
            }
            let (are, its) = if outside.len() == 1 {
                ("is", "its")
            } else {
                ("are", "their")
            };
            found.push(format!(
                "{} {are} on {net} and {} too, outside the group: the capacitance between those \
                 nets is of {its} units as well as {}'s, so it gives no coupling per unit of the \
                 group's",
                listed(&outside),
                element.other,
                listed(&element.side().0)
            ));
        }
        (!found.is_empty()).then(|| found.join("; "))
    }

    /// The terminals on `net`, which a solve of it reads: refused where it
    /// can't be solved (`net_errors`) or has none.
    fn on(&self, net: &str) -> Result<&[OnNet], Raised> {
        if let Some(why) = self.net_errors.get(net) {
            return Err(Raised::new(MIRROR_ERROR, format!("{net}: {why}")));
        }
        self.terminals
            .get(net)
            .map(Vec::as_slice)
            .filter(|on| !on.is_empty())
            .ok_or_else(|| {
                Raised::new(
                    MIRROR_ERROR,
                    format!("{net} has no terminals in the extracted netlist"),
                )
            })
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
        let on_net = self.on(net)?;
        // The current into the net at each node, in the order first met:
        // what the devices' terminals there draw, each card taking an equal
        // share of its own attributed schematic device(s)' simulated current.
        let mut injected: Vec<(&str, f64)> = Vec::new();
        let mut at_node: HashMap<&str, usize> = HashMap::new();
        for terminal in on_net {
            let allocated = &terminal.allocation;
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

    /// Why the drops of a group of `members` on `nets` can't be read, where
    /// evidence that tells cards apart is missing; none where each card that
    /// may be a member's, its sub-pool holding one, and each card of MOSFETs
    /// in parallel on the nets, whose current is its owner's, has its owner.
    ///
    /// # Errors
    ///
    /// A MirrorError, of the group, where a net can't be solved
    /// (`Context::on`) or its cards' evidence contradicts itself: every
    /// contradiction, across every net, before a missing owner.
    fn unowned(
        &self,
        group: &str,
        members: &[&Device],
        nets: &[&str],
    ) -> Result<Option<String>, Raised> {
        let names: HashSet<&str> = members.iter().map(|m| m.name.as_str()).collect();
        let mut missing = None;
        for net in nets {
            for terminal in self.on(net)? {
                let allocated = &terminal.allocation;
                let members = &allocated.members;
                if !(members.is_empty() || members.iter().any(|(d, _)| names.contains(d.as_str())))
                {
                    continue;
                }
                match allocated.owner.as_ref().map_err(|why| &**why) {
                    Ok(_) => {}
                    Err(Unowned::Missing(why)) => {
                        missing.get_or_insert_with(|| why.clone());
                    }
                    Err(Unowned::Contradicted(why)) => {
                        return Err(Raised::new(MIRROR_ERROR, format!("{group}: {why}")));
                    }
                }
            }
        }
        Ok(missing)
    }

    /// That each of `members`, a passive group's, whose cards on its end `a`
    /// all have their owners has as many as its multiplier, whatever
    /// another's evidence lacks.
    ///
    /// # Errors
    ///
    /// A MirrorError, of the group, where one has other, or its net can't be
    /// solved (`Context::on`).
    fn counted(&self, group: &str, members: &[&Device]) -> Result<(), Raised> {
        for m in members {
            let ((a, _), multiplier) = passive(m);
            let pooled: Vec<&OnNet> = (self.on(a)?.iter())
                .filter(|terminal| {
                    (terminal.allocation.members.iter()).any(|(device, _)| *device == m.name)
                })
                .collect();
            // Its count waits on the evidence that its pool's cards lack.
            if pooled
                .iter()
                .any(|terminal| terminal.allocation.owner.is_err())
            {
                continue;
            }
            let cards = (pooled.iter())
                .filter(|terminal| terminal.owner() == Some((&m.name, "a")))
                .count();
            if i64::try_from(cards) != Ok(i64::from(multiplier)) {
                return Err(Raised::new(
                    MIRROR_ERROR,
                    format!(
                        "{group}: {}'s cards in the extracted netlist are {cards}, of its \
                         multiplier {multiplier}",
                        m.name
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// The nets of `device`, one of the top module's, a MOSFET's or a passive's,
/// in its pins' order.
fn nets_of(device: &Device) -> Vec<String> {
    match &device.kind {
        Some(device::Kind::Mosfet(m)) => vec![m.d.clone(), m.g.clone(), m.s.clone()],
        _ => {
            let (a, b) = passive(device).0;
            vec![a.to_string(), b.to_string()]
        }
    }
}

/// The mean potential of `member`'s terminal `label` on `net`, over its
/// copies, the terminals of the cards that it owns (`mean`).
fn mean_of(
    on_net: &[OnNet],
    at: &HashMap<String, f64>,
    net: &str,
    member: &str,
    label: &str,
) -> Result<f64, Raised> {
    let values: Vec<f64> = on_net
        .iter()
        .filter(|terminal| terminal.owner() == Some((member, label)))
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

/// A member's unit fingers (`units`), whose sums, past 64 bits where every
/// member's fingers and multiplier are near 2^31, are whole as Python's ints
/// are.
fn unit_fingers(member: &Device) -> i128 {
    i128::from(mosfet(member).fingers) * i128::from(mosfet(member).multiplier)
}

/// Each pair of `items`, in order, as `itertools.combinations(items, 2)`.
fn combinations<T: Copy>(items: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    (0..items.len()).flat_map(move |i| (i + 1..items.len()).map(move |j| (items[i], items[j])))
}

/// The same drops of a group of MOSFETs (`drops`), `group`, each member's of
/// the cards that it owns, which leaves the drops unchecked where evidence
/// that tells cards of MOSFETs in parallel apart, a member or not, is
/// missing on the members' nets (`Context::unowned`).
fn drops(cx: &Context<'_>, group: &str, members: &[&Device]) -> Result<RuleComparison, Raised> {
    let Some(operating) = &cx.calibrated.operating else {
        return Ok(RuleComparison::unchecked(
            DROPS,
            cx.calibrated.without.clone(),
        ));
    };
    let drawn = builtin_sum(members.iter().map(|m| {
        operating
            .currents
            .get(&m.name)
            .and_then(|t| t.get("d"))
            .copied()
            .unwrap_or(0.0)
            .abs()
    }));
    let current = per(drawn, members.iter().map(|m| unit_fingers(m)).sum())?;
    if current < OFF_AMPERES {
        return Ok(RuleComparison::unchecked(
            DROPS,
            format!(
                "the members carry {} A per finger at the operating point, less than 1 nA: they are off",
                python_format::format_general(current, 3)
            ),
        ));
    }
    // Before the unit's spread is asked for, as `passive_drops` finds it.
    let shared = shared(members);
    let nets: Vec<&str> = shared.iter().map(|(net, _)| *net).collect();
    if let Some(why) = cx.unowned(group, members, &nets)? {
        return Ok(RuleComparison::unchecked(DROPS, why));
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
    for (net, labels) in shared {
        let (on_net, at) = cx.potentials(net, operating)?;
        let mut means: HashMap<&str, f64> = HashMap::new();
        for m in members {
            let found = mean_of(on_net, &at, net, &m.name, label_of(&labels, &m.name))?;
            means.insert(m.name.as_str(), found);
        }
        for (a, b) in combinations(members) {
            let spread = sqrt((ratio(1, unit_fingers(a))? + ratio(1, unit_fingers(b))?) / 2.0)?;
            let (a, b) = (a.name.as_str(), b.name.as_str());
            comparisons.push(MemberComparison {
                net: net.to_string(),
                member: Side::one(a),
                value: means[a],
                other: Side::one(b),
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

/// The same coupling of a group of MOSFETs (`coupling`), of its electrical
/// elements (`Element`) on each net that its members share, each per unit
/// finger of all its members: a member alone where no other's drain is on
/// its own's net.
fn coupling(cx: &Context<'_>, members: &[&Device]) -> Result<RuleComparison, Raised> {
    let shared = shared(members);
    let nets: Vec<&str> = shared.iter().map(|(net, _)| *net).collect();
    let sources: HashSet<&str> = shared
        .iter()
        .filter(|(_, labels)| !labels.items().any(|(_, l)| l == "g"))
        .map(|(net, _)| *net)
        .collect();
    let (absolute, relative) = CAPACITANCE_TOLERANCE;
    // Each member by its drain, but a diode's, on the gates' net, which every
    // member shares.
    let label = |m: &Device, net: &str| {
        let on = shared.iter().find(|(of, _)| *of == net);
        label_of(&on.expect("a net that the members share").1, &m.name)
    };
    let elements = elements(
        members,
        &nets,
        |m, net| drain(m, label(m, net), &sources),
        unit_fingers,
    );
    if let Some(why) = cx.partial(members, &elements) {
        return Ok(RuleComparison::unchecked(COUPLING, why));
    }
    let mut comparisons = Vec::new();
    let mut covered = 0;
    for (net, of) in &elements {
        let mut values: Vec<(&Element<'_>, f64)> = Vec::new();
        for element in of {
            let total = cx.capacitance(element.other, net);
            values.push((element, per(total, element.units)?));
        }
        for ((a, va), (b, vb)) in combinations(&values) {
            let (member, other) = (a.side(), b.side());
            if cx.covered(&member, &other, [net, a.other], [net, b.other])? {
                covered += 1;
                continue;
            }
            comparisons.push(MemberComparison {
                net: net.to_string(),
                member,
                value: va,
                other,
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

/// The same drops of a group of resistors or capacitors (`passive_drops`),
/// `group`, each member's of the cards that it owns: of members in
/// parallel, the cards whose points its drawn units hold
/// (`allocation::Owner`), which leaves the drops unchecked where evidence
/// that tells them apart is missing (`Context::unowned`).
fn passive_drops(
    cx: &Context<'_>,
    group: &str,
    members: &[&Device],
) -> Result<RuleComparison, Raised> {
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
    let names_of: HashSet<&str> = members.iter().map(|m| m.name.as_str()).collect();
    let nets: Vec<&str> = members
        .iter()
        .flat_map(|m| {
            let (ends, _) = passive(m);
            [ends.0, ends.1]
        })
        .collect::<BTreeSet<&str>>()
        .into_iter()
        .collect();
    // Whose each card is depends on the extraction, the cells and the DC
    // state alone, never on a spread, so that the planner asks for the
    // units that the report reads.
    let missing = cx.unowned(group, members, &nets)?;
    cx.counted(group, members)?;
    if let Some(why) = missing {
        return Ok(RuleComparison::unchecked(DROPS, why));
    }
    let unit = match spread_of(cx, members, DROPS)? {
        Ok(unit) => unit,
        Err(unchecked) => return Ok(unchecked),
    };
    // A terminal that is a member's own end, of the cards that it owns.
    let own_end = |terminal: &OnNet| {
        terminal.owner().is_some_and(|(device, label)| {
            names_of.contains(device) && (label == end_a || label == end_b)
        })
    };
    // Each end's potential, from its net's pin; on a net without one, from
    // the mean of what else connects to it, outsiders' ends and bodies
    // among it, or of the group's ends alone.
    let mut on: HashMap<&str, &[OnNet]> = HashMap::new();
    let mut at: HashMap<&str, HashMap<String, f64>> = HashMap::new();
    for net in nets {
        let (on_net, mut found) = cx.potentials(net, operating)?;
        if !cx.ports.contains(net) {
            let (group, others): (Vec<&OnNet>, Vec<&OnNet>) =
                on_net.iter().partition(|terminal| own_end(terminal));
            let at_node = |terminals: Vec<&OnNet>| -> Vec<f64> {
                (terminals.into_iter())
                    .map(|terminal| found[&terminal.node])
                    .collect()
            };
            let (group, others) = (at_node(group), at_node(others));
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
        let (na, nb) = (i128::from(passive(a).1), i128::from(passive(b).1));
        let spread = sqrt((ratio(1, na)? + ratio(1, nb)?) / 2.0)?;
        comparisons.push(MemberComparison {
            net: String::new(),
            member: Side::one(&a.name),
            value: share_of(&a.name),
            other: Side::one(&b.name),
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

/// An electrical element of a group, on a net that its members share: the
/// members whose net that they don't share is one too, `other`, a MOSFET's
/// drain's, as the capacitance between the two nets is of all their units at
/// once. Its units are its members' units summed.
struct Element<'a> {
    other: &'a str,
    /// Its members, in the group's order.
    members: Vec<&'a Device>,
    units: i128,
}

/// On each of the nets `shared` that `members` all share, in their order,
/// the elements of the members by the net that each doesn't share there,
/// `other`, in the order first met, unless that net is shared too; each
/// member with its count of units, `units`, which the caller gives.
fn elements<'a>(
    members: &[&'a Device],
    shared: &[&'a str],
    other: impl Fn(&'a Device, &'a str) -> &'a str,
    units: impl Fn(&'a Device) -> i128,
) -> Vec<(&'a str, Vec<Element<'a>>)> {
    let mut elements: Vec<(&str, Vec<Element<'_>>)> = Vec::new();
    for &net in shared {
        let mut of: Vec<Element<'_>> = Vec::new();
        for &m in members {
            let other = other(m, net);
            if shared.contains(&other) {
                continue;
            }
            // Products of two counts of 32 bits at most, which no number of
            // members sums past 128.
            match of.iter_mut().find(|element| element.other == other) {
                Some(element) => {
                    element.members.push(m);
                    element.units += units(m);
                }
                None => of.push(Element {
                    other,
                    members: vec![m],
                    units: units(m),
                }),
            }
        }
        elements.push((net, of));
    }
    elements
}

impl Element<'_> {
    /// Its side in a comparison: its members' names in the order of their
    /// names' letters and numbers, as a group's name orders them
    /// (`circuit::names::in_order`).
    fn side(&self) -> Side {
        let names: Vec<&str> = self.members.iter().map(|m| m.name.as_str()).collect();
        Side(
            (circuit::names::in_order(&names).into_iter())
                .map(str::to_string)
                .collect(),
        )
    }
}

/// `names` for people, "C9", "C9 and X1/C1", "C9, X1/C1 and X2/C1".
pub(crate) fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The same coupling of a group of resistors or capacitors
/// (`passive_coupling`), of its electrical elements (`Element`) on each net
/// that its members share, each per unit of all its members: a member alone
/// where no other is on its two nets.
fn passive_coupling(
    cx: &Context<'_>,
    kind: Compared,
    members: &[&Device],
) -> Result<RuleComparison, Raised> {
    let mut shared: Option<HashSet<&str>> = None;
    for m in members {
        let (a, b) = passive(m).0;
        let pair: HashSet<&str> = [a, b].into();
        shared = Some(match shared {
            None => pair,
            Some(so_far) => so_far.intersection(&pair).copied().collect(),
        });
    }
    let mut shared: Vec<&str> = shared.unwrap_or_default().into_iter().collect();
    shared.sort_unstable();
    // On each net that the members all share, the elements of the members
    // by their other ends, each of its multiplier of units: the pairs to
    // compare are each two of a net's, found before the units' spread is
    // asked for, as Python's list of them was, and walked after it, never
    // held whole.
    let elements = elements(
        members,
        &shared,
        |m, net| {
            let (a, b) = passive(m).0;
            [a, b].into_iter().find(|end| *end != net).unwrap_or(net)
        },
        |m| i128::from(passive(m).1),
    );
    if let Some(why) = cx.partial(members, &elements) {
        return Ok(RuleComparison::unchecked(COUPLING, why));
    }
    let any_pair = elements.iter().any(|(_, of)| of.len() >= 2);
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
    for (net, of) in &elements {
        let of: Vec<&Element<'_>> = of.iter().collect();
        for (a, b) in combinations(&of) {
            let totals = [cx.capacitance(a.other, net), cx.capacitance(b.other, net)];
            let (n_a, n_b) = (a.units, b.units);
            let values = (per(totals[0], n_a)?, per(totals[1], n_b)?);
            let limit = match &unit {
                None => absolute + relative * python_max(values.0, values.1),
                Some(unit) => {
                    let spread = sqrt((ratio(1, n_a)? + ratio(1, n_b)?) / 2.0)?;
                    MISMATCH_FRACTION * unit.spread * unit.value / 1e-15 * spread
                }
            };
            let (member, other) = (a.side(), b.side());
            if cx.covered(&member, &other, [net, a.other], [net, b.other])?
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
                member,
                value: values.0,
                other,
                other_value: values.1,
                limit,
                unit: "fF",
            });
        }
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
/// reading the extracted passives' sizes of `evidence`, the extraction's
/// typed result's, and cell mappings from `pdk`; of its flat schematic, its
/// own (`compare::Schematic`), found where a group asks.
pub fn compare_groups(
    cards: &[Card<'_>],
    package: &Package,
    pdk: &Pdk,
    evidence: &Evidence,
    calibrated: &Calibrated,
) -> Result<Vec<GroupComparison>, Raised> {
    compare_groups_of(cards, package, pdk, evidence, calibrated, None)
}

/// `compare_groups`, of the flat schematic `schematic`, a report's that the
/// pairs' comparison read first, where it is given, else found where a
/// group asks, after what the groups read before it.
pub fn compare_groups_of(
    cards: &[Card<'_>],
    package: &Package,
    pdk: &Pdk,
    evidence: &Evidence,
    calibrated: &Calibrated,
    schematic: Option<&compare::Schematic<'_>>,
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
    // The flat schematic's mirror images and its one walk, with its
    // devices' paths, which the cards' candidates, the flat nets, the
    // attribution, the cards' owners and the coupling's index of the devices
    // in parallel read.
    let own;
    let schematic = match schematic {
        Some(given) => given,
        None => {
            own = compare::Schematic::of(package)?;
            &own
        }
    };
    let sizing = Sizing::of(pdk, evidence);
    let extracted = schematic.extracted(cards, &sizing.extracted_cells)?;
    let mut allocated = allocation::allocate_cards(extracted, schematic, &sizing)?;
    let mut terminals: HashMap<String, Vec<OnNet>> = HashMap::new();
    for (card, card_alloc) in extracted.iter().zip(allocated.cards) {
        let alloc = match card_alloc {
            Ok(alloc) => alloc,
            Err(why) => {
                for terminal in &card.terminals {
                    (allocated.net_errors.entry(terminal.net.clone()))
                        .or_insert_with(|| Rc::clone(&why));
                }
                continue;
            }
        };
        if alloc.owner == Owner::Dummy {
            continue;
        }
        for terminal in &card.terminals {
            // The owner's own label on this pin, kept before the terminal's
            // devices are filtered to those that supply its current.
            let owner = match &alloc.owner {
                Owner::Member(device) => match terminal.members.iter().find(|(d, _)| d == device) {
                    Some(&(_, label)) => Ok(Some((device.clone(), label))),
                    None => Err(Rc::new(Unowned::Contradicted(format!(
                        "the card {} of {} has no pin of its owner, {device}, on {}",
                        card.extracted.name, card.name, terminal.net
                    )))),
                },
                Owner::Pooled | Owner::Dummy => Ok(None),
                Owner::Unowned(why) => Err(Rc::clone(why)),
            };
            let members = (terminal.members.iter())
                .filter(|(device, _)| alloc.members.contains(device))
                .cloned()
                .collect();
            terminals
                .entry(terminal.net.clone())
                .or_default()
                .push(OnNet {
                    allocation: TerminalAllocation {
                        members,
                        copies: alloc.copies,
                        owner,
                    },
                    node: terminal.node.clone(),
                });
        }
    }
    let capacitances: HashMap<BTreeSet<String>, f64> =
        parasitics::capacitances(cards, &schematic.nets)?
            .into_iter()
            .map(|(pair, farads)| (pair, farads / 1e-15))
            .collect();
    let networks = networks::networks(cards, &schematic.nets)?;
    let cx = Context {
        package,
        devices,
        ports,
        mirrors: &schematic.mirrors,
        terminals,
        net_errors: allocated.net_errors,
        capacitances,
        networks,
        calibrated,
        beside: beside(&schematic.walk),
        compared_pairs: OnceCell::new(),
    };
    let mut results = Vec::new();
    for group in found {
        let ordered: Vec<String> = circuit::names::in_order(&group.members)
            .into_iter()
            .map(str::to_string)
            .collect();
        let label = circuit_references::group(&ordered);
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
        let mut rules = Vec::new();
        if electrical.contains(&(Electrical::WIRING_DROP_MATCH as i32)) {
            rules.push(match kind {
                Compared::Mosfet => drops(&cx, &label, &members)?,
                Compared::Resistor | Compared::Capacitor => passive_drops(&cx, &label, &members)?,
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
