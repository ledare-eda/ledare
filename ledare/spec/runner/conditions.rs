// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec's conditions, resolved as ledare/spec/conditions.py resolves them,
//! so that each test plans at the conditions that its Python form did, in
//! their order, and each condition crosses the protocol as the one that
//! conditions.py gives (`condition_proto` of protocol.py): a test's axes,
//! each value with each of every later axis's, the axes of the block's own
//! among them (`sweep`), its supplies above the PDK's cap at the cap, and
//! two that the cap makes one, one; a population's samples and cases around
//! a condition; and an instance's condition of its own (`at`).

use buffa::EnumValue;
use expectations::gradients::{CASES, CURRENT_FACTOR_GRADIENT, THRESHOLD_GRADIENT};
use measurement_rust_proto::ledare as measurement;
use measurement_rust_proto::ledare::NamedQuantity;
use pdk_rust_proto::ledare::Pdk;
use pdk_rust_proto::ledare::voltage_figure::Figure;
use pdk_rust_proto::ledare::voltage_figures::Kind;
use pdk_rust_proto::ledare::voltages::Answer;
use quantity_rust_proto::ledare::Quantity;
use spec_format::model::{Axis, ConditionOverride, MonteCarlo, axis, monte_carlo};
use spec_format::{Expanded, Factor};

use crate::compile::{self, WiringAblation};

/// The device class whose nominal supply a condition's supply is a scale of,
/// and whose figures cap it (conditions.py's `SUPPLY_CLASS`).
pub const SUPPLY_CLASS: &str = "core";

/// The MOSFETs' corners and the resistors' and capacitors', by Ledare's
/// standard names, in conditions.py's order, which an axis that names none
/// takes.
pub const ALL_CORNERS: [&str; 5] = ["tt", "ff", "ss", "fs", "sf"];
pub const ALL_PASSIVE_CORNERS: [&str; 5] = ["tt", "ll", "hh", "hl", "lh"];

/// The typical resistors and capacitors, at which a condition that names no
/// passive corner simulates (the simulator's `TYPICAL_PASSIVE_CORNER`).
pub const TYPICAL_PASSIVE_CORNER: &str = "tt";

pub const NOMINAL_TEMPERATURE_C: f64 = 27.0;

/// A gradient across the block under test (`ledare.sim.gradient.Gradient`):
/// its parameter, "threshold" or "current_factor", its fingers' polarity,
/// its direction and its size, in V/m of the threshold or 1/m of the
/// current factor.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub parameter: &'static str,
    pub polarity: &'static str,
    pub dx: f64,
    pub dy: f64,
    pub size: f64,
}

/// A condition, every field of conditions.py's `Condition` but its PDK and
/// its estimates, which every condition of a check carries alike
/// (`BlockUnderTest.estimated`), and of a look's Monte Carlo sample which
/// devices draw mismatch, and of a case of its wiring ablation what it leaves
/// out, which conditions.py's has no field of.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub corner: String,
    pub passive_corner: String,
    pub temperature_c: f64,
    /// The supply as a fraction of the nominal supply of `SUPPLY_CLASS`.
    pub supply_scale: f64,
    /// For a Monte Carlo sample, its number, from 1, and what varies.
    pub sample: u32,
    pub mismatch: bool,
    pub process: bool,
    /// The axes of the block's own (`sweep`), each its name, its value and
    /// its unit, as its sweep states it, sorted by name, as conditions.py's
    /// `values`: two conditions are one where their values are, in the same
    /// unit.
    pub values: Vec<(String, f64, String)>,
    pub gradient: Option<Gradient>,
    /// Of a Monte Carlo sample of a look's population that says which
    /// devices draw, its mask; none of every other condition, a check's
    /// samples among them, so that their requests are as they were.
    pub mask: Option<Mask>,
    /// Of a case of a look's wiring ablation, what it leaves out of the
    /// block's wiring; none of all of the wiring and of every other condition,
    /// so that their requests are a check's.
    pub ablation: Option<WiringAblation>,
}

/// The case of a wiring ablation that leaves out all of the wiring.
pub const NO_WIRING: &str = "no wiring";

/// `ablation` as a line says it, by its case: `without C outn+outp|vdd`.
pub fn ablation_words(ablation: &WiringAblation) -> String {
    if ablation.case == NO_WIRING {
        NO_WIRING.to_string()
    } else {
        format!("without {}", ablation.case)
    }
}

/// Which devices of a Monte Carlo sample draw mismatch, by their paths from
/// the testbench (`compile::MismatchMask`; proposals/done/mismatch_budget.md):
/// those at or under `Only`'s paths, every device but those at or under
/// `Without`'s, or none, each list sorted, as the look's reader reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mask {
    Only(Vec<String>),
    Without(Vec<String>),
    None,
}

impl Mask {
    /// The mask of `population`, a look's `monte_carlo(...)`: `only = []`
    /// none; none where it states neither `only` nor `without`.
    pub fn of(population: &MonteCarlo) -> Option<Mask> {
        let paths = |found: &spec_format::model::References| {
            let mut paths: Vec<String> = found.names.iter().map(|n| n.name.clone()).collect();
            paths.sort();
            paths
        };
        match &population.mask {
            Some(monte_carlo::Mask::Only(found)) if found.names.is_empty() => Some(Mask::None),
            Some(monte_carlo::Mask::Only(found)) => Some(Mask::Only(paths(found))),
            Some(monte_carlo::Mask::Without(found)) => Some(Mask::Without(paths(found))),
            None => None,
        }
    }

    /// `message` as it crosses (`proto`), its kind's paths as given.
    ///
    /// # Errors
    ///
    /// A mask of no kind, or of `none` false.
    pub fn from_proto(message: &compile::MismatchMask) -> Result<Mask, String> {
        match &message.kind {
            Some(compile::mismatch_mask::Kind::Only(list)) => Ok(Mask::Only(list.paths.clone())),
            Some(compile::mismatch_mask::Kind::Without(list)) => {
                Ok(Mask::Without(list.paths.clone()))
            }
            Some(compile::mismatch_mask::Kind::None(true)) => Ok(Mask::None),
            Some(compile::mismatch_mask::Kind::None(false)) | None => Err(
                "the condition's mismatch mask states none of only, without and none".to_string(),
            ),
        }
    }

    /// As the compiler reads it (`compile::MismatchMask`).
    pub fn proto(&self) -> compile::MismatchMask {
        let list = |paths: &[String]| {
            Box::new(compile::PathList {
                paths: paths.to_vec(),
                ..Default::default()
            })
        };
        compile::MismatchMask {
            kind: Some(match self {
                Mask::Only(paths) => compile::mismatch_mask::Kind::Only(list(paths)),
                Mask::Without(paths) => compile::mismatch_mask::Kind::Without(list(paths)),
                Mask::None => compile::mismatch_mask::Kind::None(true),
            }),
            ..Default::default()
        }
    }
}

impl Default for Condition {
    /// The nominal condition.
    fn default() -> Condition {
        Condition {
            corner: "tt".to_string(),
            passive_corner: TYPICAL_PASSIVE_CORNER.to_string(),
            temperature_c: NOMINAL_TEMPERATURE_C,
            supply_scale: 1.0,
            sample: 0,
            mismatch: false,
            process: false,
            values: Vec::new(),
            gradient: None,
            mask: None,
            ablation: None,
        }
    }
}

/// `quantity`'s value in `unit`, or why it has none, as `value_in` refuses
/// a quantity without its value or its unit.
pub fn value_in(quantity: &Quantity, unit: &str, what: &str) -> Result<f64, String> {
    let (Some(value), Some(given)) = (quantity.value, quantity.unit.as_deref()) else {
        return Err(format!(
            "{what} is a quantity without its value or its unit"
        ));
    };
    quantity::convert(value, given, unit).map_err(|error| format!("{what}: {error}"))
}

/// The nominal supply of `pdk`'s device class `class`, in V.
pub fn nominal_supply(pdk: &Pdk, class: &str) -> Result<f64, String> {
    let Some(found) = pdk.device_classes.iter().find(|found| found.name == class) else {
        let names: Vec<&str> = pdk.device_classes.iter().map(|c| c.name.as_str()).collect();
        return Err(format!(
            "{} has no device class {class:?} (it has: {})",
            pdk.name,
            names.join(", ")
        ));
    };
    let supply = found.nominal_supply.as_option().ok_or_else(|| {
        format!(
            "{}'s device class {class} states no nominal supply",
            pdk.name
        )
    })?;
    value_in(
        supply,
        "V",
        &format!("{}'s nominal supply of {class}", pdk.name),
    )
}

/// The cap on the supplies that a test states on a PDK (conditions.py's
/// `SupplyCap`): the nominal supply of `SUPPLY_CLASS` and the highest that
/// the PDK's voltage figures allow its devices, in V; and what those figures
/// are and where they come from, as the descriptor says.
#[derive(Clone, Debug, PartialEq)]
pub struct SupplyCap {
    pub nominal: f64,
    pub highest: f64,
    pub kind: EnumValue<Kind>,
    pub source: String,
}

impl SupplyCap {
    /// The cap as a scale of the nominal supply.
    pub fn scale(&self) -> f64 {
        self.highest / self.nominal
    }

    /// Whether a stated `scale` is above the cap, by its supply.
    pub fn lowers(&self, scale: f64) -> bool {
        self.nominal * scale > self.highest
    }

    /// The scale that a stated `scale` is simulated at: the cap's where it
    /// lowers it, else the stated one. Tests' conditions, an instance's own
    /// condition and the view's words of it all apply it.
    pub fn applied(&self, scale: f64) -> f64 {
        if self.lowers(scale) {
            self.scale()
        } else {
            scale
        }
    }
}

/// The cap on the supplies that a test states on `pdk` (conditions.py's
/// `supply_cap`): the least of the figures of `SUPPLY_CLASS`'s MOSFETs that
/// a supply bounds, of either polarity, with the sources of those that are
/// it, each once, in their order, a figure's own or else the answer's; none
/// where the descriptor gives none of them.
pub fn supply_cap(pdk: &Pdk) -> Result<Option<SupplyCap>, String> {
    let nominal = nominal_supply(pdk, SUPPLY_CLASS)?;
    let Some(signoff) = pdk.signoff.as_option() else {
        return Ok(None);
    };
    let Some(voltages) = signoff.voltages.as_option() else {
        return Ok(None);
    };
    let Some(Answer::Limits(limits)) = &voltages.answer else {
        return Ok(None);
    };
    let mut given: Vec<(f64, &str)> = Vec::new();
    for mosfets in limits
        .mosfets
        .iter()
        .filter(|mosfets| mosfets.device_class == SUPPLY_CLASS)
    {
        for terminals in [mosfets.nmos.as_option(), mosfets.pmos.as_option()]
            .into_iter()
            .flatten()
        {
            // conditions.py's `SUPPLY_BOUNDED`.
            for figure in [
                &terminals.gate_source,
                &terminals.gate_drain,
                &terminals.gate_body,
                &terminals.drain_source,
                &terminals.reverse_bias,
            ] {
                let Some(figure) = figure.as_option() else {
                    continue;
                };
                let Some(Figure::AtMost(at_most)) = &figure.figure else {
                    continue;
                };
                let volts = value_in(at_most, "V", "a voltage figure")?;
                let source = if figure.source.is_empty() {
                    voltages.source.as_str()
                } else {
                    figure.source.as_str()
                };
                given.push((volts, source));
            }
        }
    }
    // Python's `min`: the first of the least.
    let mut highest: Option<f64> = None;
    for &(volts, _) in &given {
        if highest.is_none_or(|least| volts < least) {
            highest = Some(volts);
        }
    }
    let Some(highest) = highest else {
        return Ok(None);
    };
    let mut sources: Vec<&str> = Vec::new();
    for &(volts, source) in &given {
        if volts == highest && !sources.contains(&source) {
            sources.push(source);
        }
    }
    Ok(Some(SupplyCap {
        nominal,
        highest,
        kind: limits.kind,
        source: sources.join("; "),
    }))
}

/// The supplies that `expanded`, a test's conditions, state, as scales of
/// the nominal supply, that `cap` lowers, in increasing order, each once
/// (conditions.py's `above_cap`).
pub fn above_cap(expanded: &Expanded, cap: &SupplyCap) -> Vec<f64> {
    let mut stated: Vec<f64> = expanded
        .axes()
        .into_iter()
        .filter_map(|found| match &found.kind {
            Some(axis::Kind::Supplies(numbers)) => Some(numbers.values.iter().copied()),
            _ => None,
        })
        .flatten()
        .filter(|&scale| cap.lowers(scale))
        .collect();
    stated.sort_by(f64::total_cmp);
    stated.dedup();
    stated
}

/// One axis's value, as conditions.py's assignments hold it.
#[derive(Clone, Debug)]
enum Assigned {
    Corner(String),
    PassiveCorner(String),
    Temperature(f64),
    Supply(f64),
    /// An axis of the block's own: its name, its value and its unit.
    Swept(String, f64, String),
    /// A point of a `points` axis: each column's name, value and unit.
    Point(Vec<(String, f64, String)>),
}

/// Builds one `Condition` from an axis `assignment`, optionally applying
/// `cap` to explicit supply scales.
fn condition_from_assignment(assignment: Vec<Assigned>, cap: Option<&SupplyCap>) -> Condition {
    let mut condition = Condition::default();
    // conditions.py's `values`, a dict by name, sorted when the
    // condition is made.
    let mut swept: std::collections::BTreeMap<String, (f64, String)> =
        std::collections::BTreeMap::new();
    for value in assignment {
        match value {
            Assigned::Corner(corner) => condition.corner = corner,
            Assigned::PassiveCorner(corner) => condition.passive_corner = corner,
            Assigned::Temperature(t) => condition.temperature_c = t,
            Assigned::Supply(scale) => {
                condition.supply_scale = cap.map_or(scale, |cap| cap.applied(scale));
            }
            Assigned::Swept(name, value, unit) => {
                swept.insert(name, (value, unit));
            }
            Assigned::Point(columns) => {
                for (name, value, unit) in columns {
                    swept.insert(name, (value, unit));
                }
            }
        }
    }
    condition.values = swept
        .into_iter()
        .map(|(name, (value, unit))| (name, value, unit))
        .collect();
    condition
}

/// Returns whether `expanded` authors the same condition more than once
/// before PDK supply-cap coalescing. Distinct authored supplies that a PDK's
/// supply cap lowers to one voltage are NOT duplicates here.
pub fn has_duplicate_authored(expanded: &Expanded) -> Result<bool, String> {
    let mut seen: Vec<Condition> = Vec::new();
    for assignment in assignments(expanded)? {
        let condition = condition_from_assignment(assignment, None);
        if seen.contains(&condition) {
            return Ok(true);
        }
        seen.push(condition);
    }
    Ok(false)
}

/// The conditions of a test whose conditions are `expanded`, a sum of
/// products, each formula of conditions expanded (`Expanded`), on `pdk`, in
/// conditions.py's order (`assignments`); a supply above the PDK's cap at
/// the cap, and two conditions that the cap makes one, once; no axis, the
/// nominal condition alone.
pub fn resolve(expanded: &Expanded, pdk: &Pdk) -> Result<Vec<Condition>, String> {
    let assignments = assignments(expanded)?;
    let cap = supply_cap(pdk)?;
    let mut at_cap: Vec<Condition> = Vec::new();
    let mut resolved = Vec::new();
    for assignment in assignments {
        let condition = condition_from_assignment(assignment, cap.as_ref());
        if let Some(cap) = &cap
            && condition.supply_scale == cap.scale()
        {
            if at_cap.contains(&condition) {
                continue;
            }
            at_cap.push(condition.clone());
        }
        resolved.push(condition);
    }
    Ok(resolved)
}

/// The assignments of `expanded`, conditions.py's: each product's after
/// those of the products before it, as its `+` joins two sets; and of a
/// product, each of its first factor's with each of its next's, and so on,
/// the first factor's slowest, as its `*` multiplies them, a factor that is
/// a sum its own assignments in their order.
fn assignments(expanded: &Expanded) -> Result<Vec<Vec<Assigned>>, String> {
    let mut all = Vec::new();
    for product in &expanded.products {
        let mut assignments: Vec<Vec<Assigned>> = vec![Vec::new()];
        for factor in product {
            let values: Vec<Vec<Assigned>> = match factor {
                Factor::Axis(found) => values(found)?
                    .into_iter()
                    .map(|value| vec![value])
                    .collect(),
                Factor::Sum(sum) => self::assignments(sum)?,
            };
            assignments = assignments
                .iter()
                .flat_map(|before| {
                    values.iter().map(move |value| {
                        let mut after = before.clone();
                        after.extend(value.iter().cloned());
                        after
                    })
                })
                .collect();
        }
        all.extend(assignments);
    }
    Ok(all)
}

/// The values of `found`, an axis, each as conditions.py's assignments
/// hold it.
fn values(found: &Axis) -> Result<Vec<Assigned>, String> {
    Ok(match &found.kind {
        Some(axis::Kind::Corners(names)) => names_or(&names.names, &ALL_CORNERS)
            .into_iter()
            .map(Assigned::Corner)
            .collect(),
        Some(axis::Kind::PassiveCorners(names)) => names_or(&names.names, &ALL_PASSIVE_CORNERS)
            .into_iter()
            .map(Assigned::PassiveCorner)
            .collect(),
        Some(axis::Kind::Temperatures(numbers)) => numbers
            .values
            .iter()
            .map(|&t| Assigned::Temperature(t))
            .collect(),
        Some(axis::Kind::Supplies(numbers)) => numbers
            .values
            .iter()
            .map(|&s| Assigned::Supply(s))
            .collect(),
        Some(axis::Kind::Sweep(sweep)) => {
            let name = &sweep.name.name;
            let mut values = Vec::new();
            for value in &sweep.values {
                let (value, unit) = spec_format::written_quantity(value)
                    .map_err(|(_, why)| format!("the axis {name}: {why}"))?;
                values.push(Assigned::Swept(name.clone(), value, unit));
            }
            values
        }
        Some(axis::Kind::Points(points)) => {
            let name = &points.name.name;
            let mut values = Vec::new();
            for (row_index, row) in points.rows.iter().enumerate() {
                if row.values.len() != points.columns.len() {
                    return Err(format!(
                        "row {} of points({}): has {} values, expected {}",
                        row_index + 1,
                        spec_format::quote(name),
                        row.values.len(),
                        points.columns.len()
                    ));
                }
                let mut assigned = Vec::with_capacity(points.columns.len());
                for (col, value) in points.columns.iter().zip(&row.values) {
                    let (value, unit) =
                        spec_format::written_quantity(value).map_err(|(_, why)| {
                            format!("the axis {name}, column {}: {why}", col.name)
                        })?;
                    assigned.push((col.name.clone(), value, unit));
                }
                values.push(Assigned::Point(assigned));
            }
            values
        }
        None => return Err("an axis of conditions of no kind".to_string()),
        Some(axis::Kind::Formula(name)) => {
            return Err(format!(
                "{} is a formula of conditions, which a test's conditions read expanded (`Formulas::expanded`)",
                name.name
            ));
        }
    })
}

/// The names that `names` gives, or every one of `all` where it gives none.
fn names_or(names: &[spec_format::model::Reference], all: &[&str]) -> Vec<String> {
    if names.is_empty() {
        all.iter().map(|name| name.to_string()).collect()
    } else {
        names.iter().map(|name| name.name.clone()).collect()
    }
}

/// The Monte Carlo samples of `condition`, 1 to `samples`, each dealing
/// mismatch and no process variation, as `spec.MonteCarlo` declares them,
/// to the devices that `mask` selects, a look's population's, or to every
/// device where it has none, as a check's.
pub fn monte_carlo(condition: &Condition, samples: u32, mask: Option<&Mask>) -> Vec<Condition> {
    (1..=samples)
        .map(|sample| Condition {
            sample,
            mismatch: true,
            process: false,
            mask: mask.cloned(),
            ..condition.clone()
        })
        .collect()
}

/// `condition` in each of a look's wiring ablation's `cases`, in their order.
pub fn ablated(condition: &Condition, cases: &[Option<WiringAblation>]) -> Vec<Condition> {
    (cases.iter())
        .map(|case| Condition {
            ablation: case.clone(),
            ..condition.clone()
        })
        .collect()
}

/// The gradients' sixteen cases of `condition`, in gradient_cases.bzl's
/// order (`spec.gradient_conditions`): each a parameter's gradient of a
/// polarity's fingers along an axis, at its size and its sign.
pub fn gradients(condition: &Condition) -> Vec<Condition> {
    CASES
        .iter()
        .map(|&(parameter, polarity, axis, sign)| {
            let size = if parameter == "threshold" {
                THRESHOLD_GRADIENT
            } else {
                CURRENT_FACTOR_GRADIENT
            };
            Condition {
                gradient: Some(Gradient {
                    parameter,
                    polarity,
                    dx: if axis == "x" { 1.0 } else { 0.0 },
                    dy: if axis == "y" { 1.0 } else { 0.0 },
                    size: sign * size,
                }),
                ..condition.clone()
            }
        })
        .collect()
}

/// `condition` with what `at`, an instance's condition of its own, sets:
/// its corner, its temperature and its supply, with an explicit supply
/// above `cap` lowered to `cap.scale()`, as `resolve` caps a test's own
/// `supplies(...)`.
pub fn overridden(
    condition: &Condition,
    at: &ConditionOverride,
    cap: Option<&SupplyCap>,
) -> Condition {
    let mut found = condition.clone();
    if let Some(corner) = at.corner.as_option() {
        found.corner = corner.name.clone();
    }
    if let Some(temperature) = at.temperature {
        found.temperature_c = temperature;
    }
    if let Some(supply) = at.supply {
        found.supply_scale = cap.map_or(supply, |cap| cap.applied(supply));
    }
    found
}

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

impl Condition {
    /// The supply, in V, as conditions.py's `vdd` computes it.
    pub fn vdd(&self, pdk: &Pdk) -> Result<f64, String> {
        Ok(nominal_supply(pdk, SUPPLY_CLASS)? * self.supply_scale)
    }

    /// Its axes of the block's own as a report and a call record them, each
    /// a quantity in its sweep's unit, by name.
    fn swept(&self) -> Vec<NamedQuantity> {
        self.values
            .iter()
            .map(|(name, value, unit)| NamedQuantity {
                name: name.clone(),
                quantity: buffa::MessageField::some(quantity(*value, unit)),
                ..Default::default()
            })
            .collect()
    }

    /// The value of its axis of the block's own named `name`, in the unit
    /// that its sweep states, as conditions.py's `condition[name]` gives it.
    pub fn swept_value(&self, name: &str) -> Option<(f64, &str)> {
        self.values
            .iter()
            .find(|(found, _, _)| found == name)
            .map(|(_, value, unit)| (*value, unit.as_str()))
    }

    /// The condition as a report records it (conditions.py's `proto`), its
    /// supply `vdd`, in V (`vdd`): its passive corner left empty where it is
    /// the typical one, and its temperature, its supply and its axes of the
    /// block's own as quantities.
    pub fn recorded(&self, vdd: f64) -> measurement::Condition {
        let passive_corner = if self.passive_corner == TYPICAL_PASSIVE_CORNER {
            String::new()
        } else {
            self.passive_corner.clone()
        };
        measurement::Condition {
            corner: self.corner.clone(),
            passive_corner,
            temperature: buffa::MessageField::some(quantity(self.temperature_c, "degC")),
            vdd: buffa::MessageField::some(quantity(vdd, "V")),
            swept: self.swept(),
            sample: i32::try_from(self.sample).unwrap_or(i32::MAX),
            ..Default::default()
        }
    }

    /// Its axes of the block's own as a call records them (`compile::Swept`),
    /// each a quantity in its sweep's unit, by name.
    fn compile_swept(&self) -> Vec<compile::Swept> {
        self.values
            .iter()
            .map(|(name, value, unit)| compile::Swept {
                name: name.clone(),
                quantity: buffa::MessageField::some(quantity(*value, unit)),
                ..Default::default()
            })
            .collect()
    }

    /// The condition as a type's call holds it (`condition_proto`).
    pub fn proto(&self) -> compile::Condition {
        let mut found = compile::Condition {
            corner: self.corner.clone(),
            passive_corner: self.passive_corner.clone(),
            temperature: buffa::MessageField::some(quantity(self.temperature_c, "degC")),
            supply_scale: buffa::MessageField::some(quantity(self.supply_scale, "1")),
            supply_class: SUPPLY_CLASS.to_string(),
            sample: self.sample,
            mismatch: self.mismatch,
            process: self.process,
            swept: self.compile_swept(),
            mismatch_mask: self.mask.as_ref().map(Mask::proto).into(),
            wiring_ablation: self.ablation.clone().into(),
            ..Default::default()
        };
        if let Some(gradient) = &self.gradient {
            let size = if gradient.parameter == "threshold" {
                compile::gradient::Size::Threshold(Box::new(quantity(gradient.size, "V/m")))
            } else {
                compile::gradient::Size::CurrentFactor(Box::new(quantity(gradient.size, "1/m")))
            };
            found.gradient = buffa::MessageField::some(compile::Gradient {
                polarity: gradient.polarity.to_string(),
                dx: gradient.dx,
                dy: gradient.dy,
                size: Some(size),
                ..Default::default()
            });
        }
        found
    }
}
