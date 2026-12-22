// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The electromigration check of a target, as its report's action measures
//! it (check.py's `measure_target`), of the cells' message read as a tree
//! (`cell_tree`) and the readings that the readings' action wrote
//! (signoff_readings), with no Python (proposals/done/layout_in_rust.md, step
//! 16g): its layout measured at every condition of its use, or reported as
//! unchecked; the cell read flat, as shapes.py's `Flat` reads it, its
//! fingers (tree_fingers) and its devices' inlets (entering.rs); what
//! enters its regions at each DC state and over each activity's period,
//! as inlets.py's `Inlets.entering` gives it; the measuring (measuring.rs);
//! how each steered DC state's pair splits its current; what the spec
//! declares and refuses; each figure's estimate of the limits; and the
//! wires in a child's cell named by the child's target. Each in the
//! Python's order, with its words, its arithmetic the Python's.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use cell_tree::{Nets, Overflow, Tree};
use circuit::intents;
use circuit::modules::Modules;
use circuit::symmetry;
use circuit_rust_proto::ledare::{Module, Package, device, module, port};
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use electromigration_report_rust_proto::ledare::{ElectromigrationReport, SteeredSplit};
use em_network::entering::{self, Finger, Inlets, Read};
use em_network::measuring::{self, Derive, Derived, Entering, FLOOR, RegionGroups, State};
use em_network::{
    Cell, CutRule, Face, MESH_ASPECT, MESH_SIZE, Name, Pin, Raised as Built, Rules, Shape,
};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use geometry::Rect;
use ledare_literals::quoted;
use pdk_rust_proto::ledare::Pdk;
use placed_passives::Walk;
use python_format::format_g;
use readings_rust_proto::ledare::PoolReadings;
use readings_rust_proto::ledare::pool_readings::StoredTerminal;
use signoff_readings::{
    At, Class, Dict, Failure, PartMeasured, Plots, PoolPart, Raised, Readings, Stored,
};
use tech::Tech;

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;

/// The catalogue's field of the electromigration limits, which names their
/// fills (check_estimates.py's `ELECTROMIGRATION`).
const ELECTROMIGRATION: &str = "electromigration";

/// The rule that a block with a differential pair at its inputs breaks
/// where it declares no steered state (check.py's `_STEERING_RULE`).
const STEERING_RULE: &str = "decisions/specs.md, \"A block with a differential pair at its inputs \
                             declares its steered states, ...\"";

/// What a DC state's devices draw, by device and terminal, in amperes, or
/// each at each time of an activity's period (entering.py's `Measured`,
/// `Waveforms`), as the readings give them (readings.py's `currents`).
///
/// Or an activity's period that names its plot's rows (readings.proto's
/// `Stored`), whose devices' currents the check reads of the plot where it
/// needs them (`StoredEntering`), none held; one for each of the readings'
/// periods of values, which the readings that share its values share.
#[derive(Clone, Debug, PartialEq)]
pub enum Measured {
    Held(Dict<String, Dict<String, f64>>),
    Cycled {
        times: Vec<f64>,
        currents: Dict<String, Dict<String, Vec<f64>>>,
    },
    Stored(Rc<Stored>),
}

/// The PDK's electromigration limits filled from Ledare's estimates, as the
/// check's answers file gives them (descriptor_answers.py's `of`): each
/// fill's record, in their order; and of each estimate of a column above
/// the PDK's hottest that fills one, Ledare's derating of the hottest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    pub fills: Vec<EstimatedFigure>,
    pub deratings: Dict<String, f64>,
}

impl Limits {
    /// What `answers` keeps of the fills: a QuantityError of a derating
    /// that isn't a number of no unit.
    pub fn of(answers: &DescriptorAnswers) -> Result<Limits, Raised> {
        let mut deratings = Dict::new();
        for column in answers.planned.iter().filter(|c| !c.declined) {
            let derating = quantity::value_in(
                &column.derating.as_option().cloned().unwrap_or_default(),
                "1",
            )
            .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))?;
            deratings.insert(column.estimate.clone(), derating);
        }
        Ok(Limits {
            fills: answers.fills.clone(),
            deratings,
        })
    }
}

/// What a target's check reads: its drawn cells, its circuit, its PDK's
/// descriptor with the electromigration limits that the check holds, and
/// its rules; the readings of its spec and its pool, and the pool's results
/// that their periods name; the target, as errors name it; and the limits'
/// fills, where its answers give them.
pub struct Check<'a> {
    pub tree: &'a Tree,
    pub package: &'a Package,
    pub pdk: &'a Pdk,
    pub tech: &'a Tech,
    pub readings: &'a PoolReadings,
    pub plots: &'a Plots,
    pub target: &'a str,
    pub limits: Option<&'a Limits>,
}

/// The report that a target's action writes (check.py's `measure_target`):
/// what it measures (`measure_layout`), the pool's part read by `pool`
/// where the check reads it; what kept it from measuring as its error,
/// `uncovered` naming a declined column above the PDK's hottest that would
/// have covered the use; and each wire over its limit in a child's cell
/// named by the child's target. What the Python let through it raises.
pub fn measure_target(
    check: &Check<'_>,
    pool: impl FnOnce() -> Result<Dict<At, Measured>, Failure>,
    uncovered: impl FnOnce(&str) -> Result<String, Raised>,
) -> Result<ElectromigrationReport, Raised> {
    let readings = Readings(check.readings);
    match measure_layout(check, pool) {
        Ok((mut measured, _)) => {
            if readings.given() && measured.unchecked.is_empty() {
                mark_children(&mut measured, check.readings);
            }
            Ok(measured)
        }
        Err(Failure::Reported(words)) => {
            let mut report = ElectromigrationReport {
                cell: check.tree.name(0).to_string(),
                pdk: check.pdk.name.clone(),
                error: uncovered(&words)?,
                ..Default::default()
            };
            declare(&mut report, check)?;
            Ok(report)
        }
        Err(Failure::Raised(raised)) => Err(raised),
    }
}

/// check.py's `measure_layout`: the current in the wires and cuts of the
/// target's layout at every DC state and over every activity's period at
/// every condition of its use, whose currents `pool` reads, and the
/// problems; what the spec declares; and whose each limit is. Reported as
/// unchecked: a target without a spec, and a spec that declares no DC
/// state and no activity. What the Python reported (a PDK without limits, a
/// use that states no lifetime or that no limits cover, a layout or a
/// circuit that the check can't measure) is `Failure::Reported`.
pub fn measure_layout(
    check: &Check<'_>,
    pool: impl FnOnce() -> Result<Dict<At, Measured>, Failure>,
) -> Result<(ElectromigrationReport, Vec<String>), Failure> {
    let readings = Readings(check.readings);
    let mut report = ElectromigrationReport {
        cell: check.tree.name(0).to_string(),
        pdk: check.pdk.name.clone(),
        ..Default::default()
    };
    if !readings.given() {
        report.unchecked = format!("{} has no spec", check.target);
    } else if readings.declared().is_empty() {
        report.unchecked = format!(
            "its spec declares no DC state and no activity: {}; {}",
            readings.no_operating_point().unwrap_or("None"),
            readings.no_activity().unwrap_or("None")
        );
    }
    if !report.unchecked.is_empty() {
        declare(&mut report, check)?;
        return Ok((report, Vec::new()));
    }
    let conditions = readings.conditions(check.tech, check.target, check.pdk)?;
    let Some(first) = conditions.first() else {
        return Err(Raised::new(Class::IndexError, "list index out of range").into());
    };
    let currents = pool()?;
    let (mut measured, problems) = measure(check, first.temperature_c, &currents)?;
    measured.conditions = signoff_readings::described(&conditions);
    measured.steered = steered_splits(check.readings, check.package, &currents)?;
    measured.error = problems.join("\n");
    declare(&mut measured, check)?;
    if let Some(limits) = check.limits {
        mark_estimates(&mut measured, limits);
    }
    Ok((measured, problems))
}

/// readings.py's `currents`: each DC state's currents and each activity's
/// at each condition, of the pool's `part`, refused as the check refuses
/// it (`pool_part`), each period's devices' waveforms fetched by `fetch`,
/// by the reading's and the device's indices, of a period that names its
/// plot's rows its `Stored` given by `stored`, by the reading's index, a
/// later reading of a state and condition in an earlier one's place.
pub fn currents(
    part: &PoolPart,
    fetch: impl Fn(usize, usize) -> Result<Dict<String, Vec<f64>>, Raised>,
    mut stored: impl FnMut(usize) -> Result<Rc<Stored>, Raised>,
) -> Result<Dict<At, Measured>, Failure> {
    let part = signoff_readings::pool_part(part)?;
    let mut found = Dict::new();
    for (k, reading) in part.currents.iter().enumerate() {
        let at = At {
            state: reading.state.clone(),
            condition: reading.condition.clone(),
        };
        let measured = match &reading.measured {
            PartMeasured::Held(values) => {
                let values = values
                    .as_ref()
                    .map_err(|raised| Failure::Raised(raised.clone()))?;
                Measured::Held(
                    (values.iter())
                        .map(|(device, terminals)| {
                            let terminals =
                                terminals.iter().map(|(t, v)| (t.to_string(), v)).collect();
                            (device.to_string(), terminals)
                        })
                        .collect(),
                )
            }
            PartMeasured::Cycled { times, devices } => Measured::Cycled {
                times: times.clone(),
                currents: (devices.iter().enumerate())
                    .map(|(d, name)| Ok((name.clone(), fetch(k, d)?)))
                    .collect::<Result<_, Raised>>()?,
            },
            PartMeasured::Stored { .. } => Measured::Stored(stored(k)?),
            PartMeasured::Unset => Measured::Held(Dict::new()),
            PartMeasured::Failed(words) => {
                return Err(Failure::Raised(signoff_readings::failed(&at, words)));
            }
        };
        found.insert(at, measured);
    }
    Ok(found)
}

/// A crate's refusal as the Python raised or reported it: the network's
/// ElectromigrationError reported, the rest raised.
pub fn built(raised: Built) -> Failure {
    let (class, words) = match raised {
        Built::Electromigration(words) => return Failure::Reported(words),
        Built::Assertion(words) => (Class::AssertionError, words),
        Built::Overflow(words) => (Class::OverflowError, words),
        Built::Value(words) => (Class::ValueError, words),
        Built::Index(words) => (Class::IndexError, words),
        Built::ZeroDivision(words) => (Class::ZeroDivisionError, words),
        Built::Memory(words) => (Class::MemoryError, words),
        Built::Key(key) => (Class::KeyError, key.to_string()),
    };
    Failure::Raised(Raised::new(class, words))
}

/// The rules' refusal: a TechError reported, the others raised as Python
/// raised them.
fn tech_failure(error: tech::Error) -> Failure {
    signoff_readings::tech_failure(error)
}

/// The Python's OverflowError of a shape moved past 64 bits as the cell is
/// read flat.
fn overflow(_: Overflow) -> Failure {
    Failure::Raised(Raised::new(
        Class::OverflowError,
        "a coordinate past the 64 bits that a Rect or a Transform holds",
    ))
}

/// The cell flat, as shapes.py's `Flat` reads it: every shape of the top
/// cell and the cells placed in it, on its net as the top names it, the
/// path of each, and which instance one level down holds it, with its net
/// as that instance's cell names it; the top's own pins. The poly checks
/// read it so too (signoff/poly_currents).
pub struct Flat {
    pub shapes: Vec<Shape>,
    pub paths: Vec<String>,
    /// Each flat shape's net as its own cell names it (`message.net`), before
    /// a parent instance binds child ports together.
    pub local_nets: Vec<Name>,
    /// Placed cells whose composed placement turns them a quarter
    /// (`rotation % 180 != 0`).
    pub quarter_cells: HashSet<String>,
    /// Capacitor top plates whose cell records them as turned 90/270 degrees,
    /// transformed into the top cell's coordinates, keyed by `(path, rect)`.
    pub turned_plates: HashSet<(String, Rect)>,
    pub held: Vec<(String, String)>,
    pub pins: Vec<Pin>,
    pub nets: Nets,
}

/// Whether any placement anywhere in `tree` has an empty name or contains `'/'`
/// (real Ledare circuits forbid both; conservatively disables child attribution
/// when synthetic layout data contains either).
pub fn has_unsafe_placement_name(tree: &Tree) -> bool {
    tree.cells().iter().any(|cell| {
        cell.instances
            .iter()
            .any(|inst| inst.name.is_empty() || inst.name.contains('/'))
    })
}

/// Each direct level-1 instance's placement transform in `tree`'s top cell, by
/// instance name; empty if any placement in `tree` has an empty name or
/// contains `'/'`.
pub fn level1_transforms(tree: &Tree) -> HashMap<String, geometry::Transform> {
    if has_unsafe_placement_name(tree) {
        return HashMap::new();
    }
    tree.cells()[0]
        .instances
        .iter()
        .map(|inst| (inst.name.clone(), inst.transform))
        .collect()
}

impl Flat {
    /// `tree`'s top cell, the layout of `package`'s top module, flat.
    /// Reports a cell drawn elsewhere, in it or placed in it, whose shapes
    /// the check doesn't know.
    pub fn of(tree: &Tree, package: &Package) -> Result<Flat, Failure> {
        let modules: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        Flat::of_with_modules(tree, &modules)
    }

    /// As [`Flat::of`], reading the circuit's modules from `modules`, a map
    /// by name holding the last module of each name in the package.
    pub fn of_with_modules(tree: &Tree, modules: &HashMap<&str, &Module>) -> Result<Flat, Failure> {
        // The walk of the placed cells (`placed_passives::Walk`), whose
        // cells drawn elsewhere are refused before the cell is read flat or
        // any placement looked up.
        let walk = Walk::of(tree);
        let external: Vec<String> = (walk.externals().iter())
            .map(|(path, at)| {
                if path.is_empty() {
                    tree.name(*at).to_string()
                } else {
                    format!("{path} ({})", tree.name(*at))
                }
            })
            .collect();
        if !external.is_empty() {
            return Err(Failure::Reported(format!(
                "{} has cells drawn elsewhere, whose shapes the check doesn't know: {}",
                tree.name(0),
                external.join(", ")
            )));
        }
        let nets = Nets::with_modules(tree, 0, modules);
        // Conservatively clear child attribution if any placement in the tree
        // uses an empty name or contains '/' (forbidden by real circuits),
        // skipping `inner` construction and lookup so synthetic slashed names
        // without a matching prefix sibling do not fail with a KeyError.
        let clear_held = has_unsafe_placement_name(tree);
        // Each instance of the top's nets, by its name, the last of a name.
        let mut inner: HashMap<&str, Nets> = HashMap::new();
        if !clear_held {
            for instance in &tree.cells()[0].instances {
                inner.insert(
                    &instance.name,
                    Nets::with_modules(tree, instance.cell, modules),
                );
            }
        }
        let mut names: HashSet<Name> = HashSet::new();
        let mut name = |of: &str| -> Name {
            if let Some(found) = names.get(of) {
                return found.clone();
            }
            let made: Name = of.into();
            names.insert(made.clone());
            made
        };
        let (mut shapes, mut paths, mut local_nets, mut held) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for flat in tree.flat(0) {
            let flat = flat.map_err(overflow)?;
            let message = flat.message(tree);
            let path: &str = &flat.path;
            shapes.push(Shape {
                layer: name(&message.layer),
                rect: flat.rect,
                net: name(&nets.net(path, &message.net)),
            });
            paths.push(path.to_string());
            local_nets.push(name(&message.net));
            held.push(if clear_held || path.is_empty() {
                (String::new(), String::new())
            } else {
                let (instance, below) = path.split_once('/').unwrap_or((path, ""));
                let net = inner
                    .get(instance)
                    .ok_or_else(|| Raised::key(instance))?
                    .net(below, &message.net);
                (instance.to_string(), net)
            });
        }
        // Each placement looked up where its path's last stands
        // (`Walk::at_path`), so that a placement past 64 bits anywhere is
        // refused at the first, and its turned plates moved there.
        let mut quarter_cells: HashSet<String> = HashSet::new();
        let mut turned_plates: HashSet<(String, Rect)> = HashSet::new();
        for placement in walk.placements() {
            let transform = walk.at_path(placement).map_err(overflow)?;
            if transform.rotation % 180 != 0 {
                quarter_cells.insert(placement.path.to_string());
            }
            for (rect, _) in walk.turned(placement, &transform).map_err(overflow)? {
                turned_plates.insert((placement.path.to_string(), rect));
            }
        }
        let pins = (tree.geometry(0).pins.iter())
            .map(|pin| Pin {
                net: name(&pin.net),
                layer: name(&pin.layer),
                rect: cell_tree::rect(pin.rect.as_option()),
            })
            .collect();
        Ok(Flat {
            shapes,
            paths,
            local_nets,
            quarter_cells,
            turned_plates,
            held,
            pins,
            nets,
        })
    }
}

/// The terminals of each kind whose nets the inlets read (inlets.py's
/// `_ENDS`): a MOSFET's bulk, a resistor's ends and body, a capacitor's and
/// a diode's ends.
fn ends_of(kind: &device::Kind) -> Vec<&String> {
    match kind {
        device::Kind::Mosfet(m) => vec![&m.b],
        device::Kind::PdkResistor(r) => vec![&r.a, &r.b, &r.body],
        device::Kind::PdkCapacitor(c) => vec![&c.a, &c.b],
        device::Kind::PdkDiode(d) => vec![&d.a, &d.c],
        device::Kind::IdealResistor(_)
        | device::Kind::IdealCapacitor(_)
        | device::Kind::IdealInductor(_)
        | device::Kind::VoltageSource(_)
        | device::Kind::CurrentSource(_)
        | device::Kind::Vcvs(_)
        | device::Kind::Vccs(_)
        | device::Kind::Switch(_) => Vec::new(),
    }
}

/// inlets.py's `inlets_of` of `flat`, `tree`'s top cell flat, the layout of
/// `package` on `pdk`: where each device lets its current into the cell's
/// nets, its fingers found as fingers.py finds them; with `poly`, where
/// the poly checks mesh poly, a gate's and a resistor's head's current
/// entering a face of poly of its own (entering.rs's `inlets_of`).
pub fn inlets(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    flat: &Flat,
    poly: bool,
) -> Result<Inlets, Failure> {
    inlets_holding(tree, package, pdk, flat, poly, false)
}

/// `inlets`, with `held_heads`, a resistor's current entering over the
/// whole of a head that its class's model holds, as the matching check's
/// same wiring reads them (inlets.py's `inlets_of`'s `held_heads`).
pub fn inlets_holding(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    flat: &Flat,
    poly: bool,
    held_heads: bool,
) -> Result<Inlets, Failure> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    inlets_holding_with_modules(tree, package, &modules, pdk, flat, poly, held_heads)
}

/// As [`inlets_holding`], reading the circuit's modules from `modules`, a
/// map by name holding the last module of each name in `package`.
#[allow(clippy::too_many_arguments)]
pub fn inlets_holding_with_modules(
    tree: &Tree,
    package: &Package,
    modules: &HashMap<&str, &Module>,
    pdk: &Pdk,
    flat: &Flat,
    poly: bool,
    held_heads: bool,
) -> Result<Inlets, Failure> {
    // What finding the fingers refuses, the crate refuses where the Python
    // found them, after what it refuses before.
    let found = tree_fingers::of_tree_with_modules(tree, modules, &pdk.layout);
    inlets_of_found(
        tree,
        package,
        modules,
        pdk,
        flat,
        poly,
        held_heads,
        found.map(|items| {
            items
                .into_iter()
                .map(|f| Finger {
                    path: f.path,
                    device: f.device,
                    channel: f.channel,
                    source_diffusion: f.source_diffusion,
                    drain_diffusion: f.drain_diffusion,
                    dummy: f.dummy,
                })
                .collect()
        }),
    )
}

/// As [`inlets_holding_with_modules`], of `fingers`, the tree's fingers that
/// the caller found already (`tree_fingers::of_tree_with_modules` of the same
/// `tree` and `modules`, whose diffusions are indices of `flat`'s shapes), so
/// that the matching check's same wiring recognises them once.
#[allow(clippy::too_many_arguments)]
pub fn inlets_holding_with_fingers(
    tree: &Tree,
    package: &Package,
    modules: &HashMap<&str, &Module>,
    pdk: &Pdk,
    flat: &Flat,
    poly: bool,
    held_heads: bool,
    fingers: &[tree_fingers::Found],
) -> Result<Inlets, Failure> {
    inlets_of_found(
        tree,
        package,
        modules,
        pdk,
        flat,
        poly,
        held_heads,
        Ok(fingers
            .iter()
            .map(|f| Finger {
                path: f.path.clone(),
                device: f.device.clone(),
                channel: f.channel,
                source_diffusion: f.source_diffusion,
                drain_diffusion: f.drain_diffusion,
                dummy: f.dummy,
            })
            .collect()),
    )
}

/// The inlets of [`inlets_holding_with_modules`], of the fingers found or of
/// what finding them refused, which fails only a cell whose inlets read them.
#[allow(clippy::too_many_arguments)]
fn inlets_of_found(
    tree: &Tree,
    package: &Package,
    modules: &HashMap<&str, &Module>,
    pdk: &Pdk,
    flat: &Flat,
    poly: bool,
    held_heads: bool,
    found: Result<Vec<Finger>, tree_fingers::Refused>,
) -> Result<Inlets, Failure> {
    let walk: Vec<(String, String)> = (tree.walk(0, ""))
        .map(|(path, at)| (path.to_string(), tree.name(at).to_string()))
        .collect();
    // Each terminal's net that the inlets read, as the top names it.
    let mut ends: HashMap<(String, String), String> = HashMap::new();
    for (path, name) in &walk {
        let Some(module) = modules.get(name.as_str()) else {
            continue;
        };
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        for device in &netlist.devices {
            let Some(kind) = &device.kind else {
                continue;
            };
            for net in ends_of(kind) {
                ends.insert((path.clone(), net.clone()), flat.nets.net(path, net));
            }
        }
    }
    let (fingers, refused) = match found {
        Ok(found) => (Some(found), None),
        Err(refused) => (None, Some(refused)),
    };
    let holds: Vec<(String, bool)> = (pdk.resistor_classes.iter())
        .map(|c| (c.name.clone(), c.heads_in_model))
        .collect();
    let junctions: Vec<(String, i32)> = (pdk.diode_classes.iter())
        .map(|c| (c.cell.clone(), c.junction.to_i32()))
        .collect();
    let read = Read {
        shapes: &flat.shapes,
        paths: &flat.paths,
        local_nets: &flat.local_nets,
        quarter_cells: &flat.quarter_cells,
        turned_plates: &flat.turned_plates,
        unread: None,
        walk: &walk,
        package,
        ends: &ends,
        fingers: fingers.as_deref(),
        rules: &pdk.layout,
        holds: &holds,
        junctions: &junctions,
    };
    entering::inlets_of_with_modules(&read, modules, poly, held_heads).map_err(|refusal| {
        match refusal {
            entering::Refused::Raised(raised) => built(raised),
            // Every name is text: the tree read them as such.
            entering::Refused::Unread => {
                Raised::new(Class::ValueError, "a name that isn't text").into()
            }
            entering::Refused::Fingers => match refused {
                Some(tree_fingers::Refused::Fingers(error)) => Failure::Reported(error.to_string()),
                _ => overflow(Overflow),
            },
        }
    })
}

/// What a passive's drawing its current enters at (inlets.py's `_PARTS`).
fn parts(kind: &str) -> &'static str {
    match kind {
        "pdk_resistor" => {
            "strips, the bodies of the PDK's resistor cells between heads of its nets"
        }
        "pdk_capacitor" => {
            "plates, the PDK's MIM capacitors' top plates over bottom plates of its nets"
        }
        _ => "diffusions, of its net under its class's markers",
    }
}

/// Whether the check lets the current of a device of `kind` into the cell's
/// nets (inlets.py's `_placed`).
fn placed(kind: &str) -> bool {
    matches!(
        kind,
        "mosfet" | "pdk_resistor" | "pdk_capacitor" | "pdk_diode"
    )
}

/// A current, one value at a DC state or one at each time of a period.
type Amperes = Vec<f64>;

/// Each device's currents, by name, its terminals' each, in their order.
type Currents<'a> = Vec<(&'a str, Vec<(&'a str, Amperes)>)>;

fn measured_currents(measured: &Measured) -> Result<(Currents<'_>, Option<&Vec<f64>>), Failure> {
    match measured {
        Measured::Held(devices) => Ok((
            (devices.iter())
                .map(|(d, t)| {
                    (
                        d.as_str(),
                        t.iter().map(|(t, v)| (t.as_str(), vec![*v])).collect(),
                    )
                })
                .collect(),
            None,
        )),
        Measured::Cycled { times, currents } => Ok((
            (currents.iter())
                .map(|(d, t)| {
                    (
                        d.as_str(),
                        t.iter().map(|(t, v)| (t.as_str(), v.clone())).collect(),
                    )
                })
                .collect(),
            Some(times),
        )),
        Measured::Stored(_) => Err(Raised::new(
            Class::ValueError,
            "a period that names its plot's rows is read where it is measured \
             (StoredEntering), not held",
        )
        .into()),
    }
}

fn device_draws(terminals: Option<&&Vec<(&str, Amperes)>>) -> bool {
    terminals.is_some_and(|t| t.iter().any(|(_, a)| a.iter().any(|v| v.abs() >= FLOOR)))
}

fn validate_device_currents(
    currents: &Currents<'_>,
    by_device: &HashMap<&str, &Vec<(&str, Amperes)>>,
    kinds: &HashMap<&str, Option<&str>>,
    passives: &HashMap<&str, &str>,
    fed: &HashSet<(&str, &str)>,
    cycled: bool,
) -> Result<(), Failure> {
    for (name, device) in currents {
        let Some(&Some(kind)) = kinds.get(name) else {
            continue;
        };
        let whole = passives.contains_key(name) || !placed(kind);
        for (terminal, amperes) in device {
            if !whole && !fed.contains(&(*name, *terminal)) {
                continue;
            }
            if let Some(bad) = amperes.iter().find(|v| !v.is_finite()) {
                return Err(Failure::Reported(format!(
                    "{name}'s current into its {terminal} is {}{}, not a finite current",
                    python_float(*bad),
                    if cycled {
                        " at a time of the period"
                    } else {
                        ""
                    }
                )));
            }
        }
        if placed(kind) {
            continue;
        }
        if device_draws(by_device.get(name)) {
            return Err(Failure::Reported(format!(
                "{name}, a {kind}, draws current, and the check knows only how MOSFETs', \
                 resistors', capacitors' and diodes' enters their nets"
            )));
        }
    }
    Ok(())
}

fn validate_drawn_passives(
    drawn_names: &[String],
    passives: &HashMap<&str, &str>,
    kinds: &HashMap<&str, Option<&str>>,
    by_device: &HashMap<&str, &Vec<(&str, Amperes)>>,
) -> Result<(), Failure> {
    let drawn: HashSet<&str> = drawn_names.iter().map(String::as_str).collect();
    let mut sorted: Vec<(&str, &str)> = passives.iter().map(|(n, w)| (*n, *w)).collect();
    sorted.sort();
    for (name, what) in sorted {
        if !drawn.contains(name) && device_draws(by_device.get(name)) {
            let kind = kinds.get(name).copied().flatten().unwrap_or("");
            return Err(Failure::Reported(format!(
                "{name}, {what}, draws current, and the cell has none of its {}",
                parts(kind)
            )));
        }
    }
    Ok(())
}

/// Each current broadcast to the period's times, as measuring.rs's
/// `by_region` broadcasts what enters each region, by NumPy's
/// `broadcast_to`'s rule: one sample to every time, its ValueError, in
/// NumPy's words, of another number.
fn broadcast_amperes(a: &Amperes, width: usize) -> Result<Amperes, Failure> {
    match a.len() {
        n if n == width => Ok(a.clone()),
        1 => Ok(vec![a[0]; width]),
        n => Err(Raised::new(
            Class::ValueError,
            format!(
                "operands could not be broadcast together with remapped shapes \
                 [original->remapped]: ({n},)  and requested shape ({width},)"
            ),
        )
        .into()),
    }
}

fn add_region_amperes(
    sums: &mut Dict<i64, Amperes>,
    region: i64,
    width: usize,
    by: &Amperes,
    f: impl Fn(f64, f64) -> f64,
) {
    let held = sums
        .get(&region)
        .cloned()
        .unwrap_or_else(|| vec![0.0; width]);
    let next: Amperes = held.iter().zip(by).map(|(s, a)| f(*s, *a)).collect();
    sums.insert(region, next);
}

/// inlets.py's `Inlets.entering`: the current that enters each region at
/// `at`, whose devices draw `measured`, a DC state's or each at each time
/// of an activity's period, each a vector of one value or of one at each
/// time, broadcast to the period's times as measure.py broadcast them;
/// none of a resistor, a capacitor or a diode that draws less than 1 pA at
/// every time, whose currents' sizes it gives apart. Reports a current that
/// it reads that isn't finite, a device of another kind than those it
/// places that draws current, and a passive that draws current where the
/// cell has none of its parts.
pub fn entering_of(inlets: &Inlets, at: &At, measured: &Measured) -> Result<Entering, Failure> {
    let (currents, times) = measured_currents(measured)?;
    let by_device: HashMap<&str, &Vec<(&str, Amperes)>> =
        currents.iter().map(|(d, t)| (*d, t)).collect();
    let kinds: HashMap<&str, Option<&str>> =
        inlets.kinds.iter().map(|(n, k)| (n.as_str(), *k)).collect();
    let passives: HashMap<&str, &str> = (inlets.passives.iter())
        .map(|(n, w)| (n.as_str(), w.as_str()))
        .collect();
    // The terminals whose currents let current in.
    let fed: HashSet<(&str, &str)> = (inlets.inlets.iter())
        .map(|i| (i.device.as_str(), i.terminal.as_str()))
        .collect();
    validate_device_currents(
        &currents,
        &by_device,
        &kinds,
        &passives,
        &fed,
        times.is_some(),
    )?;
    validate_drawn_passives(&inlets.drawn, &passives, &kinds, &by_device)?;
    let quiet: HashSet<&str> = (passives.keys())
        .copied()
        .filter(|name| !device_draws(by_device.get(name)))
        .collect();
    let width = times.map_or(1, Vec::len);
    // Each region's sums, from Python's float 0, in the order first met.
    let mut found: Dict<i64, Amperes> = Dict::new();
    let mut gross: Dict<i64, Amperes> = Dict::new();
    let mut left_out: Dict<i64, Amperes> = Dict::new();
    for inlet in &inlets.inlets {
        let current = match (by_device.get(inlet.device.as_str()))
            .and_then(|t| t.iter().rev().find(|(name, _)| *name == inlet.terminal))
        {
            Some((_, a)) => broadcast_amperes(a, width)?,
            None => vec![0.0; width],
        };
        let (part, parts) = (as_float(inlet.part), as_float(inlet.parts));
        let amperes: Amperes = current.iter().map(|a| a * part / parts).collect();
        if quiet.contains(inlet.device.as_str()) {
            add_region_amperes(&mut left_out, inlet.region, width, &amperes, |s, a| {
                s + a.abs()
            });
            continue;
        }
        // Into the net, out of the device.
        add_region_amperes(&mut found, inlet.region, width, &amperes, |s, a| s - a);
        add_region_amperes(&mut gross, inlet.region, width, &amperes, |s, a| {
            s + a.abs()
        });
    }
    Ok(Entering {
        state: at.state.clone(),
        condition: at.condition.clone(),
        times: times.cloned(),
        amperes: found.into_iter().collect(),
        gross: gross.into_iter().collect(),
        left_out: left_out.into_iter().collect(),
    })
}

/// An int or a float of a share, as Python's float.
fn as_float(amount: em_network::Amount) -> f64 {
    match amount {
        // Rust's cast rounds to the nearest, ties to even, as Python's.
        em_network::Amount::Int(n) => n as f64,
        em_network::Amount::Float(f) => f,
    }
}

/// A current that isn't finite as an f-string writes it: "nan", "inf",
/// "-inf".
fn python_float(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else if value > 0.0 {
        "inf".to_string()
    } else {
        "-inf".to_string()
    }
}

/// Groups regions that receive the exact same ordered sequence of
/// `(device, terminal, part, parts)` inlets (with finite `part`, finite
/// nonzero `parts`, and finite `part / parts`).
///
/// Any two regions with the same non-empty inlet signature receive bit-for-bit
/// identical `amperes`, `gross`, and `left_out` waveforms (and identical
/// terminal lookup / read outcomes) in both [`entering_of`] (`State::Held`)
/// and [`StoredEntering`] (`State::Derived`).
pub(crate) fn region_groups_of(inlets: &Inlets) -> RegionGroups {
    type Signature<'a> = Vec<(&'a str, &'a str, u64, u64)>;
    let mut by_region: HashMap<i64, Option<Signature<'_>>> = HashMap::new();
    let mut region_order: Vec<i64> = Vec::new();
    for inlet in &inlets.inlets {
        let entry = by_region.entry(inlet.region).or_insert_with(|| {
            region_order.push(inlet.region);
            Some(Vec::new())
        });
        let Some(sig) = entry.as_mut() else {
            continue;
        };
        let part = as_float(inlet.part);
        let parts = as_float(inlet.parts);
        if !part.is_finite() || !parts.is_finite() || parts == 0.0 || !(part / parts).is_finite() {
            *entry = None;
            continue;
        }
        sig.push((
            inlet.device.as_str(),
            inlet.terminal.as_str(),
            part.to_bits(),
            parts.to_bits(),
        ));
    }
    let mut groups_by_sig: HashMap<Signature<'_>, usize> = HashMap::new();
    let mut groups: Vec<Vec<i64>> = Vec::new();
    for region in region_order {
        let Some(Some(sig)) = by_region.remove(&region) else {
            continue;
        };
        if sig.is_empty() {
            continue;
        }
        if let Some(&idx) = groups_by_sig.get(&sig) {
            groups[idx].push(region);
        } else {
            let idx = groups.len();
            groups_by_sig.insert(sig, idx);
            groups.push(vec![region]);
        }
    }
    RegionGroups::from_groups(groups)
}

/// measure.py's `measure`: the cell flat, its inlets, what enters its
/// regions at each of `currents`, and the measuring of it, at a junction of
/// `temperature_c`; the report's figures and the problems.
fn measure(
    check: &Check<'_>,
    temperature_c: f64,
    currents: &Dict<At, Measured>,
) -> Result<(ElectromigrationReport, Vec<String>), Failure> {
    let flat = Flat::of(check.tree, check.package)?;
    let found = inlets(check.tree, check.package, check.pdk, &flat, false)?;
    let groups = region_groups_of(&found);
    // Each state held, or of a period that names its plot's rows, read
    // where it is measured, in the readings' order, the first refused
    // stopping it.
    let mut held: Vec<Entering> = Vec::new();
    let mut derived: Vec<StoredEntering<'_>> = Vec::new();
    let mut order: Vec<(bool, usize)> = Vec::with_capacity(currents.len());
    for (at, measured) in currents.iter() {
        match measured {
            Measured::Stored(stored) => {
                derived.push(StoredEntering::of(&found, at, stored.clone(), check.plots)?);
                order.push((true, derived.len() - 1));
            }
            _ => {
                held.push(entering_of(&found, at, measured)?);
                order.push((false, held.len() - 1));
            }
        }
    }
    let states: Vec<State<'_>> = (order.iter())
        .map(|&(stored, k)| {
            if stored {
                State::Derived(&derived[k])
            } else {
                State::Held(&held[k])
            }
        })
        .collect();
    measure_entering(check, &flat, temperature_c, &states, Some(&groups))
}

/// What enters a cell's regions over an activity's period that names its
/// plot's rows (`Measured::Stored`), as `entering_of` gives it of the period
/// held, derived of its devices' currents read of the plot where the
/// measuring needs them (`measuring::Derive`), so that the check holds no
/// period's currents beyond the regions that it measures at a time: its
/// state and condition, the period and the pool's results that hold it,
/// the cell's inlets, the place in the period of each inlet's terminal,
/// none of one that it lacks, whose current is none, and whether each is of
/// a passive that draws less than 1 pA at every time, whose current the
/// floor leaves out; the regions that its currents enter, in the order
/// first entered; and its number of times.
pub struct StoredEntering<'a> {
    at: &'a At,
    stored: Rc<Stored>,
    plots: &'a Plots,
    inlets: &'a Inlets,
    places: Vec<Option<(usize, usize)>>,
    quiet: Vec<bool>,
    entered: Vec<i64>,
    points: usize,
}

impl<'a> StoredEntering<'a> {
    /// The period that `stored` names at `at`, whose devices' currents
    /// enter the cell by `inlets`, read of `plots`: refused as `entering_of`
    /// refuses the period held, in its order and its words, a current that
    /// it reads that isn't finite, a device of another kind than those that
    /// it places that draws current, and a passive that draws current where
    /// the cell has none of its parts; each device's currents read once for
    /// that, a batch at a time, none held.
    pub fn of(
        inlets: &'a Inlets,
        at: &'a At,
        stored: Rc<Stored>,
        plots: &'a Plots,
    ) -> Result<StoredEntering<'a>, Failure> {
        let period = plots.period(&stored)?;
        // Of each device, by its index: of each terminal, its first value
        // that isn't finite; and whether any of its currents is 1 pA or
        // more at any time (`entering_of`'s `draws`).
        let mut scanned: Vec<(Vec<Option<f64>>, bool)> = Vec::with_capacity(stored.devices.len());
        for device in &stored.devices {
            let terminals: Vec<&StoredTerminal> = device.terminals.iter().collect();
            let mut bad: Vec<Option<f64>> = vec![None; terminals.len()];
            let mut draws = false;
            period.batches::<Raised>(&terminals, |_, series| {
                for (found, values) in bad.iter_mut().zip(series) {
                    if found.is_none() {
                        *found = values.iter().copied().find(|v| !v.is_finite());
                    }
                    draws |= values.iter().any(|v| v.abs() >= FLOOR);
                }
                Ok(())
            })?;
            scanned.push((bad, draws));
        }
        let index: HashMap<&str, usize> = (stored.devices.iter().enumerate())
            .map(|(d, device)| (device.name.as_str(), d))
            .collect();
        let draws = |name: &str| index.get(name).is_some_and(|&d| scanned[d].1);
        let kinds: HashMap<&str, Option<&str>> =
            inlets.kinds.iter().map(|(n, k)| (n.as_str(), *k)).collect();
        let passives: HashMap<&str, &str> = (inlets.passives.iter())
            .map(|(n, w)| (n.as_str(), w.as_str()))
            .collect();
        let fed: HashSet<(&str, &str)> = (inlets.inlets.iter())
            .map(|i| (i.device.as_str(), i.terminal.as_str()))
            .collect();
        for (d, device) in stored.devices.iter().enumerate() {
            let name = device.name.as_str();
            let Some(&Some(kind)) = kinds.get(name) else {
                continue;
            };
            let whole = passives.contains_key(name) || !placed(kind);
            for (t, terminal) in device.terminals.iter().enumerate() {
                if !whole && !fed.contains(&(name, terminal.name.as_str())) {
                    continue;
                }
                if let Some(bad) = scanned[d].0[t] {
                    return Err(Failure::Reported(format!(
                        "{name}'s current into its {} is {} at a time of the period, not a \
                         finite current",
                        terminal.name,
                        python_float(bad)
                    )));
                }
            }
            if placed(kind) {
                continue;
            }
            if draws(name) {
                return Err(Failure::Reported(format!(
                    "{name}, a {kind}, draws current, and the check knows only how MOSFETs', \
                     resistors', capacitors' and diodes' enters their nets"
                )));
            }
        }
        let drawn: HashSet<&str> = inlets.drawn.iter().map(String::as_str).collect();
        let mut sorted: Vec<(&str, &str)> = passives.iter().map(|(n, w)| (*n, *w)).collect();
        sorted.sort();
        for (name, what) in sorted {
            if !drawn.contains(name) && draws(name) {
                let kind = kinds.get(name).copied().flatten().unwrap_or("");
                return Err(Failure::Reported(format!(
                    "{name}, {what}, draws current, and the cell has none of its {}",
                    parts(kind)
                )));
            }
        }
        let quiet: Vec<bool> = (inlets.inlets.iter())
            .map(|inlet| passives.contains_key(inlet.device.as_str()) && !draws(&inlet.device))
            .collect();
        // Each inlet's terminal: of its device, the last of its name.
        let places = (inlets.inlets.iter())
            .map(|inlet| {
                let d = *index.get(inlet.device.as_str())?;
                let t = (stored.devices[d].terminals.iter())
                    .rposition(|terminal| terminal.name == inlet.terminal)?;
                Some((d, t))
            })
            .collect();
        let mut entered: Vec<i64> = Vec::new();
        let mut seen: HashSet<i64> = HashSet::new();
        for (inlet, quiet) in inlets.inlets.iter().zip(&quiet) {
            if !quiet && seen.insert(inlet.region) {
                entered.push(inlet.region);
            }
        }
        let points = period.points();
        drop(period);
        Ok(StoredEntering {
            at,
            stored,
            plots,
            inlets,
            places,
            quiet,
            entered,
            points,
        })
    }
}

/// What reading a period's plot refused, as the measuring raises it, which
/// fails the check's action, as a fault of the build's.
fn unread(raised: Raised) -> Built {
    Built::Value(raised.words)
}

impl Derive for StoredEntering<'_> {
    fn state(&self) -> &str {
        &self.at.state
    }

    fn condition(&self) -> &str {
        &self.at.condition
    }

    fn points(&self) -> usize {
        self.points
    }

    fn times(&self) -> Result<Vec<f64>, Built> {
        (self.plots.period(&self.stored))
            .and_then(|period| period.times())
            .map_err(unread)
    }

    fn entered(&self) -> &[i64] {
        &self.entered
    }

    /// What enters each of `regions`, the sizes of what makes it up and
    /// what the floor left out of it, as `entering_of` sums them of the
    /// period held: of each inlet into one of them, in the inlets' order,
    /// its terminal's current, of none a zero at each time, times its part
    /// over its parts, into the region out of the device, or its size
    /// left out of a quiet passive's, each sum from Python's float 0. It
    /// holds the sums, three of the period's length a region at most, and,
    /// as it adds an inlet's, its terminal's whole series, its copy scaled
    /// by its part and the sum that the new one replaces. Its callers hold
    /// more of the same period beside them, among it what measuring.rs's
    /// `wave` copies of the sums as it lays them out by region, the
    /// period's times, and what `carried_over` and `figures_over` copy of
    /// them and work in: each of the period's length, and none of another
    /// period's. The check's bound of a period's waveforms is so series of
    /// one period's length, as many for each region that it measures of it
    /// as this code makes, and no more for more periods.
    fn regions(&self, regions: &[i64]) -> Result<Derived, Built> {
        let wanted: HashMap<i64, usize> =
            (regions.iter().enumerate()).map(|(k, r)| (*r, k)).collect();
        let period = self.plots.period(&self.stored).map_err(unread)?;
        let width = self.points;
        let none = || vec![None; regions.len()];
        let mut found = Derived {
            amperes: none(),
            gross: none(),
            left_out: none(),
        };
        let add = |sums: &mut Option<Vec<f64>>, by: &[f64], f: fn(f64, f64) -> f64| {
            let held = sums.take().unwrap_or_else(|| vec![0.0; width]);
            *sums = Some(held.iter().zip(by).map(|(s, a)| f(*s, *a)).collect());
        };
        for (k, inlet) in self.inlets.inlets.iter().enumerate() {
            let Some(&at) = wanted.get(&inlet.region) else {
                continue;
            };
            let current = match self.places[k] {
                Some((d, t)) => period.series(d, t).map_err(unread)?,
                None => vec![0.0; width],
            };
            let (part, parts) = (as_float(inlet.part), as_float(inlet.parts));
            let amperes: Vec<f64> = current.iter().map(|a| a * part / parts).collect();
            if self.quiet[k] {
                add(&mut found.left_out[at], &amperes, |s, a| s + a.abs());
                continue;
            }
            // Into the net, out of the device.
            add(&mut found.amperes[at], &amperes, |s, a| s - a);
            add(&mut found.gross[at], &amperes, |s, a| s + a.abs());
        }
        Ok(found)
    }

    fn key(&self) -> usize {
        Rc::as_ptr(&self.stored) as usize
    }

    fn representative_reads_preserve_errors(&self) -> bool {
        true
    }

    fn amperes_flat(&self, regions: &[i64]) -> Result<(Vec<f64>, Vec<f64>), Built> {
        let wanted: HashMap<i64, usize> =
            (regions.iter().enumerate()).map(|(k, r)| (*r, k)).collect();
        let period = self.plots.period(&self.stored).map_err(unread)?;
        let width = self.points;
        let total = regions
            .len()
            .checked_mul(width)
            .ok_or_else(|| Built::Memory("flat waveform buffer size overflow".to_string()))?;
        let mut out = Vec::new();
        out.try_reserve_exact(total).map_err(|_| {
            Built::Memory(format!(
                "Unable to allocate {} bytes for waveform buffer ({} x {width})",
                total.saturating_mul(std::mem::size_of::<f64>()),
                regions.len()
            ))
        })?;
        out.resize(total, 0.0);
        for (k, inlet) in self.inlets.inlets.iter().enumerate() {
            let Some(&at) = wanted.get(&inlet.region) else {
                continue;
            };
            // Always read Arrow series for every matching inlet (including
            // quiet ones) so read errors on quiet inlets match `regions()`.
            let current = match self.places[k] {
                Some((d, t)) => Some(period.series(d, t).map_err(unread)?),
                None => None,
            };
            if self.quiet[k] {
                continue;
            }
            let (part, parts) = (as_float(inlet.part), as_float(inlet.parts));
            let row = &mut out[at * width..(at + 1) * width];
            match current {
                Some(current) => {
                    if current.len() != width {
                        // Fall back to the default `regions()` -> `times()` -> `by_region`
                        // path before calling `self.times()?`, preserving exact
                        // error precedence and broadcast semantics.
                        drop(out);
                        drop(period);
                        let rows = self.regions(regions)?;
                        let times = self.times()?;
                        let flat = measuring::by_region_flat(regions, width, |idx, _| {
                            rows.amperes[idx].as_deref()
                        })?;
                        measuring::validate_by_region(regions, width, |idx, _| {
                            rows.gross[idx].as_deref()
                        })?;
                        return Ok((times, flat));
                    }
                    for (slot, &a) in row.iter_mut().zip(&current) {
                        *slot -= a * part / parts;
                    }
                }
                None => {
                    // O(1) handling of absent terminal series (all zeros),
                    // preserving non-finite `0.0 * part / parts` when e.g. `parts == 0.0`.
                    let z = 0.0 * part / parts;
                    if z.to_bits() != 0 {
                        for slot in row.iter_mut() {
                            *slot -= z;
                        }
                    }
                }
            }
        }
        drop(period);
        let times = self.times()?;
        Ok((times, out))
    }
}

/// measure.py's `measure_entering`: the report's header, the rules'
/// column read first, then the cell as the crate takes it, its plates'
/// faces among it, and the crate's measuring.
fn measure_entering(
    check: &Check<'_>,
    flat: &Flat,
    temperature_c: f64,
    states: &[State<'_>],
    groups: Option<&RegionGroups>,
) -> Result<(ElectromigrationReport, Vec<String>), Failure> {
    let tech = check.tech;
    let column = tech.limit_column(temperature_c).map_err(tech_failure)?;
    // The column's temperature, as tech.py's `limit_column` gives it.
    let limits = match (check.pdk.signoff.as_option())
        .and_then(|s| s.electromigration.as_option())
        .and_then(|e| e.answer.as_ref())
    {
        Some(pdk_rust_proto::ledare::electromigration::Answer::Limits(limits)) => {
            (limits.columns.get(column))
                .and_then(|c| c.temperature.as_option())
                .cloned()
                .unwrap_or_default()
        }
        _ => Default::default(),
    };
    let limits_c = quantity::value_in(&limits, "degC")
        .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))?;
    let names = |dc: bool| -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for state in states.iter().filter(|s| s.is_dc() == dc) {
            if !found.iter().any(|name| name == state.state()) {
                found.push(state.state().to_string());
            }
        }
        found
    };
    let mut report = ElectromigrationReport {
        cell: check.tree.name(0).to_string(),
        pdk: check.pdk.name.clone(),
        temperature_c,
        limits_c,
        states: names(true),
        activities: names(false),
        ..Default::default()
    };
    let cell = cell_of(flat, check.pdk, &[])?;
    let rules = rules(tech, &flat.shapes, false)?;
    let transforms = level1_transforms(check.tree);
    let (nets, problems) = measuring::measure_states_with_transforms_and_groups(
        &cell,
        &flat.held,
        Some(&transforms),
        &rules,
        tech,
        temperature_c,
        states,
        MESH_SIZE,
        MESH_ASPECT,
        groups,
    )
    .map_err(refused)?;
    report.nets = nets;
    Ok((report, problems))
}

/// `flat` as the network takes it (network.py's `crossed`): its shapes, its
/// pins, and the faces where a capacitor's current enters each of its
/// plates on `pdk`, then those of `entries`, where a device's current
/// enters its poly, as the poly checks mesh it.
pub fn cell_of(flat: &Flat, pdk: &Pdk, entries: &[entering::Face]) -> Result<Cell, Failure> {
    let plates = entering::plates_in_flat(&flat.shapes, &flat.local_nets, &flat.paths, &pdk.layout)
        .map_err(built)?;
    let faces = (plates.into_iter())
        .flat_map(|(a, b)| [a, b])
        .chain(entries.iter().cloned())
        .map(|f| Face {
            key: f.key,
            plate: f.plate,
            layer: f.layer.as_str().into(),
            rect: f.rect,
        })
        .collect();
    Ok(Cell {
        shapes: flat.shapes.clone(),
        pins: flat.pins.clone(),
        faces,
    })
}

/// What the measuring refused, as the Python raised or reported it: the
/// network's ElectromigrationError and the rules' TechError reported, the
/// rest raised, the solve's of its class (solve.rs's `python`).
pub fn refused(refused: measuring::Refused) -> Failure {
    match refused {
        measuring::Refused::Raised(raised) => built(raised),
        measuring::Refused::Tech(error) => tech_failure(error),
        measuring::Refused::Solve(error) => {
            let (class, words) = em_network::solve::python(&error);
            Failure::Raised(Raised::new(class_of(class), words))
        }
    }
}

/// The class of the solve's refusal, by its name (solve.rs's `python`).
fn class_of(name: &str) -> Class {
    match name {
        "ValueError" => Class::ValueError,
        "MemoryError" => Class::MemoryError,
        _ => Class::RuntimeError,
    }
}

/// network.py's `_rules`: the PDK's rules that the network reads, of the
/// cell's `shapes`: the wire layers, poly among them where the poly checks
/// mesh it (`poly`), the node layers, each cut layer of a shape with a
/// net, its layers below and above and its spaces, and each wire layer's
/// least width.
pub fn rules(tech: &Tech, shapes: &[Shape], poly: bool) -> Result<Rules, Failure> {
    let mut wires: Vec<String> = tech.wires().into_iter().map(String::from).collect();
    if poly && !wires.iter().any(|w| w == "poly") {
        wires.push("poly".to_string());
    }
    let mut layers: Vec<&str> = (shapes.iter())
        .filter(|s| !s.net.is_empty())
        .map(|s| &*s.layer)
        .collect();
    layers.sort_unstable();
    layers.dedup();
    let mut cuts = HashMap::new();
    for layer in layers {
        if tech.is_cut(layer) {
            let cut = tech.cut(layer).map_err(tech_failure)?;
            cuts.insert(
                layer.to_string(),
                CutRule {
                    below: cut.below.clone(),
                    above: cut.above.clone(),
                    space_nm: cut.space_nm,
                    array_space_nm: cut.array_space_nm,
                },
            );
        }
    }
    let mut min_width_nm = HashMap::new();
    for layer in &wires {
        let width = tech.layer(layer).map_err(tech_failure)?.min_width_nm;
        min_width_nm.insert(layer.clone(), width);
    }
    Ok(Rules {
        wires,
        node_layers: tech::NODE_LAYERS.iter().map(|l| l.to_string()).collect(),
        cuts,
        min_width_nm,
    })
}

/// A differential pair at a block's inputs (check.py's `DifferentialInput`):
/// two of its input ports, mirror images of each other, and the pair's
/// MOSFETs on each, by their flat names, each with the terminal that
/// carries its side of the tail.
#[derive(Clone, Debug, PartialEq)]
pub struct DifferentialInput {
    pub input: String,
    pub image: String,
    pub on_input: Vec<(String, String)>,
    pub on_image: Vec<(String, String)>,
}

/// The symmetry's failure as the Python raised it: its SymmetryError, a
/// KeyError of what the package lacks, or a ValueError.
fn symmetry_failure(failure: symmetry::Failure) -> Raised {
    match failure {
        symmetry::Failure::Symmetry(words) => Raised::new(Class::SymmetryError, words),
        symmetry::Failure::Missing(missing) => Raised::new(Class::KeyError, missing.0),
        symmetry::Failure::Unsupported(unsupported) => {
            Raised::new(Class::ValueError, unsupported.0)
        }
    }
}

/// The MOSFETs on one side of a pair, by their flat names, each with the
/// terminal that carries its side of the tail.
type Sides = Vec<(String, String)>;

/// Resolved identity of a net inside a placed module in [`coupled`]: the
/// highest enclosing scope that owns the net, its name in that scope, and
/// whether any scope along the path marks it as a supply or ground rail.
type ResolvedNet = (usize, String, bool);

fn resolve_net(
    scope: usize,
    bindings: &HashMap<String, ResolvedNet>,
    rails: &HashSet<&str>,
    net: &str,
) -> ResolvedNet {
    if let Some((owner, name, rail)) = bindings.get(net) {
        (*owner, name.clone(), *rail || rails.contains(net))
    } else {
        (scope, net.to_string(), rails.contains(net))
    }
}

/// One stack frame of [`coupled`]'s explicit traversal down axis instances.
struct CoupledFrame {
    name: String,
    a: String,
    b: String,
    path: Vec<String>,
    scope: usize,
    bindings: HashMap<String, ResolvedNet>,
}

/// check.py's `_coupled`, of the module `name` placed at `path`: the
/// MOSFETs of its symmetric or mirrored pairs whose gates are on its nets
/// `a` and `b`, sharing their source, a net other than a supply's or
/// ground's, and not their drains; and those of each block on its axis,
/// in neither pair, whose ports `a` and `b` reach, each block's after its
/// parent's, in the order placed. A stack of its own holds the blocks to
/// visit, where the Python recursed, carrying port bindings so wrapper-level
/// rail ties or shorted drains invalidate child pairs just as
/// [`explicit_pairs`] does.
fn coupled(
    modules: &HashMap<&str, &circuit_rust_proto::ledare::Module>,
    name: &str,
    a: &str,
    b: &str,
) -> Result<(Sides, Sides), Raised> {
    let (mut on_a, mut on_b) = (Vec::new(), Vec::new());
    let mut next_scope = 1usize;
    let mut stack = vec![CoupledFrame {
        name: name.to_string(),
        a: a.to_string(),
        b: b.to_string(),
        path: Vec::new(),
        scope: 0,
        bindings: HashMap::new(),
    }];
    while let Some(CoupledFrame {
        name,
        a,
        b,
        path,
        scope,
        bindings,
    }) = stack.pop()
    {
        if path.len() > 1000 {
            return Err(Raised::recursion());
        }
        let module = *modules
            .get(name.as_str())
            .ok_or_else(|| Raised::key(&name))?;
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        let mut partners = symmetry::pairs(module).map_err(symmetry_failure)?;
        partners.extend(symmetry::mirrored(module).map_err(symmetry_failure)?);
        let devices: HashMap<&str, &circuit_rust_proto::ledare::Device> = netlist
            .devices
            .iter()
            .map(|d| (d.name.as_str(), d))
            .collect();
        let rails: HashSet<&str> = (module.ports.iter())
            .filter(|p| {
                matches!(
                    p.role.as_known(),
                    Some(port::Role::SUPPLY | port::Role::GROUND)
                )
            })
            .map(|p| p.name.as_str())
            .collect();
        let gate_a = resolve_net(scope, &bindings, &rails, &a);
        let gate_b = resolve_net(scope, &bindings, &rails, &b);
        if (gate_a.0, &gate_a.1) == (gate_b.0, &gate_b.1) {
            continue;
        }
        for (x, y) in &partners {
            let (Some(first), Some(second)) = (devices.get(x.as_str()), devices.get(y.as_str()))
            else {
                continue;
            };
            if x > y {
                continue;
            }
            let (Some(device::Kind::Mosfet(one)), Some(device::Kind::Mosfet(other))) =
                (&first.kind, &second.kind)
            else {
                continue;
            };
            if !((one.g == a && other.g == b) || (one.g == b && other.g == a)) {
                continue;
            }
            if one.d == one.s || other.d == other.s {
                continue;
            }
            let ends = |m: &circuit_rust_proto::ledare::Mosfet| -> HashSet<String> {
                [m.d.clone(), m.s.clone()].into()
            };
            let shared: Vec<String> = ends(one).intersection(&ends(other)).cloned().collect();
            if shared.len() != 1
                || shared[0] == a
                || shared[0] == b
                || rails.contains(shared[0].as_str())
            {
                continue;
            }
            let source = &shared[0];
            let drain_one_net = if one.d == *source { &one.s } else { &one.d };
            let drain_other_net = if other.d == *source {
                &other.s
            } else {
                &other.d
            };
            let resolved_source = resolve_net(scope, &bindings, &rails, source);
            let resolved_one = resolve_net(scope, &bindings, &rails, drain_one_net);
            let resolved_other = resolve_net(scope, &bindings, &rails, drain_other_net);
            if resolved_source.2
                || (resolved_source.0, &resolved_source.1) == (gate_a.0, &gate_a.1)
                || (resolved_source.0, &resolved_source.1) == (gate_b.0, &gate_b.1)
                || (resolved_one.0, &resolved_one.1) == (resolved_source.0, &resolved_source.1)
                || (resolved_other.0, &resolved_other.1) == (resolved_source.0, &resolved_source.1)
                || (resolved_one.0, &resolved_one.1) == (resolved_other.0, &resolved_other.1)
            {
                continue;
            }
            for (device, mosfet) in [(x, one), (y, other)] {
                let drain = if mosfet.d == *source { "s" } else { "d" };
                let named = (
                    cell_tree::flat_name(&path.join("/"), device),
                    drain.to_string(),
                );
                if mosfet.g == a {
                    on_a.push(named);
                } else {
                    on_b.push(named);
                }
            }
        }
        // The blocks on its axis, each visited after the last pushed, in
        // the order placed: pushed in reverse.
        let mut visits = Vec::new();
        for instance in &netlist.instances {
            if partners.contains_key(&instance.name) {
                continue;
            }
            let mut ports: Dict<String, Vec<String>> = Dict::new();
            let mut child_bindings: HashMap<String, ResolvedNet> = HashMap::new();
            for connection in &instance.connections {
                let mut held = ports.get(&connection.net).cloned().unwrap_or_default();
                held.push(connection.port.clone());
                ports.insert(connection.net.clone(), held);
                child_bindings.insert(
                    connection.port.clone(),
                    resolve_net(scope, &bindings, &rails, &connection.net),
                );
            }
            for port_a in ports.get(&a).cloned().unwrap_or_default() {
                for port_b in ports.get(&b).cloned().unwrap_or_default() {
                    let mut inner = path.clone();
                    inner.push(instance.name.clone());
                    let child_scope = next_scope;
                    next_scope += 1;
                    visits.push(CoupledFrame {
                        name: instance.module.clone(),
                        a: port_a.clone(),
                        b: port_b,
                        path: inner,
                        scope: child_scope,
                        bindings: child_bindings.clone(),
                    });
                }
            }
        }
        stack.extend(visits.into_iter().rev());
    }
    Ok((on_a, on_b))
}

/// One explicit `DifferentialPair` of a module whose gates reach two distinct
/// ports of that module, carrying which of its shared source and drain nets
/// also reach ports of that module so enclosing wrappers can re-verify the
/// source-coupled topology after port substitution.
#[derive(Clone)]
struct LiftedPair {
    port_a: String,
    port_b: String,
    dev_a: (String, String),
    dev_b: (String, String),
    tail_port: Option<String>,
    drain_a_port: Option<String>,
    drain_b_port: Option<String>,
}

/// Explicit `DifferentialPair` intents of `root` whose gates reach two
/// distinct ports of `root`, directly or through placed child blocks whose own
/// explicit differential pairs remain valid source-coupled pairs after the
/// wrapper's port substitution. Iterative post-order DFS avoids stack overflow
/// on deep module hierarchies while memoizing DAG nodes and detecting cycles.
fn explicit_pairs<'a>(
    modules: &HashMap<&'a str, &'a Module>,
    root: &'a str,
) -> Result<Vec<LiftedPair>, Raised> {
    let mut visiting: HashSet<&'a str> = HashSet::new();
    let mut cache: HashMap<&'a str, Vec<LiftedPair>> = HashMap::new();
    let mut stack: Vec<(&'a str, bool)> = vec![(root, false)];
    while let Some((name, ready)) = stack.pop() {
        if !ready {
            if cache.contains_key(name) {
                continue;
            }
            if !visiting.insert(name) {
                return Err(Raised::recursion());
            }
            let module = *modules.get(name).ok_or_else(|| Raised::key(name))?;
            stack.push((name, true));
            if let Some(module::Body::Netlist(netlist)) = &module.body {
                for instance in netlist.instances.iter().rev() {
                    let child = instance.module.as_str();
                    if visiting.contains(child) {
                        return Err(Raised::recursion());
                    }
                    if !cache.contains_key(child) {
                        stack.push((child, false));
                    }
                }
            }
            continue;
        }
        let module = modules[name];
        let mut found: Vec<LiftedPair> = Vec::new();
        if let Some(module::Body::Netlist(netlist)) = &module.body {
            let devices: HashMap<&str, &circuit_rust_proto::ledare::Device> = netlist
                .devices
                .iter()
                .map(|d| (d.name.as_str(), d))
                .collect();
            let ports: HashSet<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
            let rails: HashSet<&str> = (module.ports.iter())
                .filter(|p| {
                    matches!(
                        p.role.as_known(),
                        Some(port::Role::SUPPLY | port::Role::GROUND)
                    )
                })
                .map(|p| p.name.as_str())
                .collect();
            for (x, y) in intents::differential_pairs(module) {
                if x == y {
                    continue;
                }
                let (Some(first), Some(second)) = (devices.get(x), devices.get(y)) else {
                    continue;
                };
                let (Some(device::Kind::Mosfet(one)), Some(device::Kind::Mosfet(other))) =
                    (&first.kind, &second.kind)
                else {
                    continue;
                };
                if one.polarity != other.polarity || one.g == other.g {
                    continue;
                }
                if !ports.contains(one.g.as_str()) || !ports.contains(other.g.as_str()) {
                    continue;
                }
                if one.d == one.s || other.d == other.s {
                    continue;
                }
                let one_ends: HashSet<&str> = [one.d.as_str(), one.s.as_str()].into();
                let other_ends: HashSet<&str> = [other.d.as_str(), other.s.as_str()].into();
                let shared: Vec<&str> = one_ends.intersection(&other_ends).copied().collect();
                if shared.len() != 1
                    || shared[0] == one.g
                    || shared[0] == other.g
                    || rails.contains(shared[0])
                {
                    continue;
                }
                let source = shared[0];
                let (drain_x, drain_x_net) = if one.d == source {
                    ("s", one.s.as_str())
                } else {
                    ("d", one.d.as_str())
                };
                let (drain_y, drain_y_net) = if other.d == source {
                    ("s", other.s.as_str())
                } else {
                    ("d", other.d.as_str())
                };
                let tail_port = ports.contains(source).then(|| source.to_string());
                let drain_x_port = ports.contains(drain_x_net).then(|| drain_x_net.to_string());
                let drain_y_port = ports.contains(drain_y_net).then(|| drain_y_net.to_string());
                let dev_x = (x.to_string(), drain_x.to_string());
                let dev_y = (y.to_string(), drain_y.to_string());
                if one.g < other.g {
                    found.push(LiftedPair {
                        port_a: one.g.clone(),
                        port_b: other.g.clone(),
                        dev_a: dev_x,
                        dev_b: dev_y,
                        tail_port,
                        drain_a_port: drain_x_port,
                        drain_b_port: drain_y_port,
                    });
                } else {
                    found.push(LiftedPair {
                        port_a: other.g.clone(),
                        port_b: one.g.clone(),
                        dev_a: dev_y,
                        dev_b: dev_x,
                        tail_port,
                        drain_a_port: drain_y_port,
                        drain_b_port: drain_x_port,
                    });
                }
            }
            for instance in &netlist.instances {
                let inner = &cache[instance.module.as_str()];
                if inner.is_empty() {
                    continue;
                }
                let mut by_port: HashMap<&str, &str> = HashMap::new();
                for connection in &instance.connections {
                    by_port.insert(connection.port.as_str(), connection.net.as_str());
                }
                for pair in inner {
                    let (Some(&net_a), Some(&net_b)) = (
                        by_port.get(pair.port_a.as_str()),
                        by_port.get(pair.port_b.as_str()),
                    ) else {
                        continue;
                    };
                    if net_a == net_b || !ports.contains(net_a) || !ports.contains(net_b) {
                        continue;
                    }
                    let tail_net = pair
                        .tail_port
                        .as_deref()
                        .and_then(|p| by_port.get(p).copied());
                    let drain_a_net = pair
                        .drain_a_port
                        .as_deref()
                        .and_then(|p| by_port.get(p).copied());
                    let drain_b_net = pair
                        .drain_b_port
                        .as_deref()
                        .and_then(|p| by_port.get(p).copied());
                    if let Some(tail) = tail_net
                        && (rails.contains(tail)
                            || tail == net_a
                            || tail == net_b
                            || drain_a_net == Some(tail)
                            || drain_b_net == Some(tail))
                    {
                        continue;
                    }
                    if drain_a_net.is_some() && drain_a_net == drain_b_net {
                        continue;
                    }
                    let lifted_a = (
                        cell_tree::flat_name(&instance.name, &pair.dev_a.0),
                        pair.dev_a.1.clone(),
                    );
                    let lifted_b = (
                        cell_tree::flat_name(&instance.name, &pair.dev_b.0),
                        pair.dev_b.1.clone(),
                    );
                    let tail_port = tail_net.filter(|n| ports.contains(n)).map(str::to_string);
                    let drain_a_port = drain_a_net
                        .filter(|n| ports.contains(n))
                        .map(str::to_string);
                    let drain_b_port = drain_b_net
                        .filter(|n| ports.contains(n))
                        .map(str::to_string);
                    if net_a < net_b {
                        found.push(LiftedPair {
                            port_a: net_a.to_string(),
                            port_b: net_b.to_string(),
                            dev_a: lifted_a,
                            dev_b: lifted_b,
                            tail_port,
                            drain_a_port,
                            drain_b_port,
                        });
                    } else {
                        found.push(LiftedPair {
                            port_a: net_b.to_string(),
                            port_b: net_a.to_string(),
                            dev_a: lifted_b,
                            dev_b: lifted_a,
                            tail_port,
                            drain_a_port: drain_b_port,
                            drain_b_port: drain_a_port,
                        });
                    }
                }
            }
        }
        visiting.remove(name);
        cache.insert(name, found);
    }
    Ok(cache.remove(root).unwrap_or_default())
}

/// Appends each `(device, terminal)` of `added` into `target`, deduplicating
/// exact `(device, terminal)` entries while refusing conflicting drain
/// terminals for the same flat MOSFET (as when overlapping `symmetric` and
/// `differential_pair` intents couple opposite ends of one MOSFET).
fn merge_side(top: &str, target: &mut Sides, added: Sides) -> Result<(), Raised> {
    for (device, end) in added {
        if let Some((_, existing)) = target.iter().find(|(d, _)| *d == device) {
            if *existing != end {
                let (first, second) = if existing.as_str() < end.as_str() {
                    (existing.as_str(), end.as_str())
                } else {
                    (end.as_str(), existing.as_str())
                };
                return Err(Raised::new(
                    Class::SymmetryError,
                    format!(
                        "{top}: device {} has conflicting drain terminals ({}, {}) in its \
                         differential pairs",
                        quoted(&device),
                        quoted(first),
                        quoted(second),
                    ),
                ));
            }
            continue;
        }
        target.push((device, end));
    }
    Ok(())
}

/// check.py's `differential_inputs`: the differential pairs at the inputs
/// of `package`'s top module, from its symmetric/mirrored pairs and its
/// explicit `DifferentialPair` intents, the first in name order first.
pub fn differential_inputs(package: &Package) -> Result<Vec<DifferentialInput>, Raised> {
    let modules: HashMap<&str, &circuit_rust_proto::ledare::Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let top = *modules
        .get(package.top.as_str())
        .ok_or_else(|| Raised::key(&package.top))?;
    if !matches!(top.body, Some(module::Body::Netlist(_))) {
        return Ok(Vec::new());
    }
    let inputs: HashSet<&str> = (top.ports.iter())
        .filter(|p| p.direction.as_known() == Some(port::Direction::INPUT))
        .map(|p| p.name.as_str())
        .collect();
    let images =
        symmetry::partial(&Modules::of(package), &package.top).map_err(symmetry_failure)?;
    let mut by_pair: BTreeMap<(String, String), (Sides, Sides)> = BTreeMap::new();
    for (net, image) in &images {
        if !inputs.contains(net.as_str()) || !inputs.contains(image.as_str()) || net >= image {
            continue;
        }
        let (on_net, on_image) = coupled(&modules, &package.top, net, image)?;
        if !on_net.is_empty() && !on_image.is_empty() {
            let entry = by_pair.entry((net.clone(), image.clone())).or_default();
            merge_side(&package.top, &mut entry.0, on_net)?;
            merge_side(&package.top, &mut entry.1, on_image)?;
        }
    }
    for pair in explicit_pairs(&modules, &package.top)? {
        if !inputs.contains(pair.port_a.as_str()) || !inputs.contains(pair.port_b.as_str()) {
            continue;
        }
        let entry = by_pair.entry((pair.port_a, pair.port_b)).or_default();
        merge_side(&package.top, &mut entry.0, vec![pair.dev_a])?;
        merge_side(&package.top, &mut entry.1, vec![pair.dev_b])?;
    }
    let mut counterparts: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (first, second) in by_pair.keys() {
        counterparts
            .entry(first.as_str())
            .or_default()
            .insert(second.as_str());
        counterparts
            .entry(second.as_str())
            .or_default()
            .insert(first.as_str());
    }
    for (input, others) in &counterparts {
        if others.len() > 1 {
            let listed: Vec<String> = others.iter().map(|name| quoted(name)).collect();
            return Err(Raised::new(
                Class::SymmetryError,
                format!(
                    "{}: input {} is paired with more than one input ({})",
                    package.top,
                    quoted(input),
                    listed.join(", ")
                ),
            ));
        }
    }
    Ok(by_pair
        .into_iter()
        .map(|((input, image), (on_input, on_image))| DifferentialInput {
            input,
            image,
            on_input,
            on_image,
        })
        .collect())
}

/// Each DC state and activity that holds inputs above their mirror images,
/// by name, with those inputs (readings.py's `steered_hooks`), a later
/// hook of a name in an earlier one's place.
fn steered_hooks(readings: &PoolReadings) -> Dict<String, Vec<String>> {
    let mut found = Dict::new();
    if let Some(declared) = readings.declared.as_option() {
        for state in &declared.states {
            if let Some(steered) = &state.steered {
                found.insert(state.name.clone(), vec![steered.clone()]);
            }
        }
        for activity in &declared.activities {
            if !activity.steered.is_empty() {
                found.insert(activity.name.clone(), activity.steered.clone());
            }
        }
    }
    found
}

/// check.py's `steering_problem`: what is wrong with what `target`'s spec
/// says of its steered states, as its `readings` give them, given its
/// circuit, `package`.
pub fn steering_problem(
    readings: &PoolReadings,
    package: &Package,
    target: &str,
) -> Result<Option<String>, Raised> {
    let pairs = match differential_inputs(package) {
        Ok(pairs) => pairs,
        Err(raised) if raised.class == Class::SymmetryError => {
            return Ok(Some(format!(
                "{target}'s schematic's pairs can't say which inputs are a pair: {}",
                raised.words
            )));
        }
        Err(raised) => return Err(raised),
    };
    let mut images: HashMap<&str, &str> = HashMap::new();
    for p in &pairs {
        images.insert(&p.input, &p.image);
    }
    for p in &pairs {
        images.insert(&p.image, &p.input);
    }
    let hooks = steered_hooks(readings);
    let refusal = (readings.declared.as_option()).and_then(|d| d.no_steering.as_deref());
    let named = if pairs.is_empty() {
        "none".to_string()
    } else {
        (pairs.iter())
            .map(|p| format!("{} and {}", p.input, p.image))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut wrong: Vec<String> = (hooks.iter())
        .flat_map(|(hook, inputs)| {
            (inputs.iter())
                .filter(|name| !images.contains_key(name.as_str()))
                .map(move |name| format!("{hook}'s {}", quoted(name)))
        })
        .collect();
    wrong.sort();
    if !wrong.is_empty() {
        return Ok(Some(format!(
            "{target}'s spec marks {} steered, but no differential pair of its schematic has such \
             an input (its pairs of inputs: {named}): a steered hook names an input port on the \
             gates of a source-coupled pair that the schematic's symmetric, mirrored or \
             differential_pair intents pair with another input ({STEERING_RULE})",
            wrong.join(", ")
        )));
    }
    if let Some(refusal) = refusal {
        if pairs.is_empty() {
            return Ok(Some(format!(
                "{target}'s spec says no_steering={}, but its schematic has no differential pair \
                 at its inputs, two input ports on the gates of a source-coupled pair that its \
                 symmetric, mirrored or differential_pair intents pair with each other: remove it \
                 from the spec's class statement",
                quoted(refusal)
            )));
        }
        return Ok(None);
    }
    let held: HashSet<&str> = hooks
        .iter()
        .flat_map(|(_, inputs)| inputs.iter().map(String::as_str))
        .collect();
    let missing: Vec<&str> = (pairs.iter())
        .flat_map(|p| [p.input.as_str(), p.image.as_str()])
        .filter(|name| !held.contains(name))
        .collect();
    if missing.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "{target}'s schematic has a differential pair at its inputs ({named}), but its spec \
         declares no DC state or activity that holds {}, as wear follows the most current that \
         each side carries: mark the hook that does, @operating_point(steered=...) or \
         @activity(steered=...) with the input that it holds high, or say why its use holds no \
         input apart, no_steering=\"why\" in its class statement ({STEERING_RULE})",
        (missing.iter())
            .map(|name| format!("{name} above {}", images[name]))
            .collect::<Vec<_>>()
            .join(", ")
    )))
}

/// check.py's `steered_splits`: how the pair of `package` splits its
/// current at each DC state that the spec declares, as its `readings` give
/// them, that holds an input above its mirror image, at the condition of
/// `currents` where it is the most even.
pub fn steered_splits(
    readings: &PoolReadings,
    package: &Package,
    currents: &Dict<At, Measured>,
) -> Result<Vec<SteeredSplit>, Raised> {
    let found_pairs = match differential_inputs(package) {
        Ok(pairs) => pairs,
        Err(raised) if raised.class == Class::SymmetryError => return Ok(Vec::new()),
        Err(raised) => return Err(raised),
    };
    let mut pairs: HashMap<String, (DifferentialInput, bool)> = HashMap::new();
    for pair in found_pairs {
        for (name, first) in [(pair.input.clone(), true), (pair.image.clone(), false)] {
            pairs.insert(name, (pair.clone(), first));
        }
    }
    let mut steered_states: Dict<String, Option<String>> = Dict::new();
    if let Some(declared) = readings.declared.as_option() {
        for state in &declared.states {
            steered_states.insert(state.name.clone(), state.steered.clone());
        }
    }
    let mut found = Vec::new();
    for (state, steered) in steered_states.iter() {
        let Some(steered) = steered else {
            continue;
        };
        let Some((pair, first)) = pairs.get(steered) else {
            continue;
        };
        let (high, low) = if *first {
            (&pair.on_input, &pair.on_image)
        } else {
            (&pair.on_image, &pair.on_input)
        };
        let mut best: Option<(f64, f64, f64, String)> = None;
        for (at, measured) in currents.iter() {
            let Measured::Held(devices) = measured else {
                continue;
            };
            if at.state != *state {
                continue;
            }
            let current = |name: &str, end: &str| -> Result<f64, Raised> {
                let device = devices
                    .get(&name.to_string())
                    .ok_or_else(|| Raised::key(name))?;
                Ok(device
                    .get(&end.to_string())
                    .ok_or_else(|| Raised::key(end))?
                    .abs())
            };
            // Python's `sum`, from the int 0.
            let mut through = 0.0;
            for (name, end) in high {
                through += current(name, end)?;
            }
            let mut beside = 0.0;
            for (name, end) in low {
                beside += current(name, end)?;
            }
            let total = through + beside;
            if total < FLOOR {
                continue;
            }
            let share = through / total;
            let other = 1.0 - share;
            let even = if other < share { other } else { share };
            if best.as_ref().is_none_or(|b| even > b.0) {
                best = Some((even, share, total, at.condition.clone()));
            }
        }
        let Some((_, share, total, condition)) = best else {
            continue;
        };
        found.push(SteeredSplit {
            state: state.clone(),
            input: steered.clone(),
            image: if *first {
                pair.image.clone()
            } else {
                pair.input.clone()
            },
            input_devices: high.iter().map(|(n, _)| n.clone()).collect(),
            image_devices: low.iter().map(|(n, _)| n.clone()).collect(),
            input_share: share,
            amperes: total,
            condition,
            ..Default::default()
        });
    }
    Ok(found)
}

/// check.py's `declare`: what the target's spec says of what the check
/// reads, so that its test judges it from the report alone.
fn declare(report: &mut ElectromigrationReport, check: &Check<'_>) -> Result<(), Raised> {
    let readings = Readings(check.readings);
    if !readings.given() {
        return Ok(());
    }
    report.declared = readings.declared();
    report.no_operating_point = readings.no_operating_point().unwrap_or("").to_string();
    report.no_activity = readings.no_activity().unwrap_or("").to_string();
    if !report.declared.is_empty() {
        report.steering =
            steering_problem(check.readings, check.package, check.target)?.unwrap_or_default();
    }
    Ok(())
}

/// A figure's place within its hazard's answer (check_estimates.py's
/// `_place`): its key's parts, then its field.
fn place(fill: &EstimatedFigure) -> Vec<&str> {
    let mut found: Vec<&str> = if fill.figure.is_empty() {
        Vec::new()
    } else {
        fill.figure.split(": ").collect()
    };
    if !fill.field.is_empty() {
        found.push(&fill.field);
    }
    found
}

/// check.py's `mark_estimates`: each of Ledare's estimates that gives a
/// limit of the report's column, named on each layer that it held, and in
/// its words, with how many it held; and, of a column's, Ledare's
/// derating.
fn mark_estimates(report: &mut ElectromigrationReport, limits: &Limits) {
    let column = format!("{} °C", format_g(report.limits_c));
    let mut whole: Option<usize> = None;
    let mut layers: Dict<String, usize> = Dict::new();
    for (k, fill) in limits.fills.iter().enumerate() {
        if fill.hazard != ELECTROMIGRATION {
            continue;
        }
        let place = place(fill);
        if place.first() != Some(&column.as_str()) {
            continue;
        }
        if place.len() == 1 {
            whole = Some(k);
        } else {
            layers.insert(place[1].to_string(), k);
        }
    }
    let mut held: HashMap<usize, i32> = HashMap::new();
    for net in &mut report.nets {
        for measured in &mut net.layers {
            let fill = layers.get(&measured.layer).copied().or(whole);
            let limit = measured.worst.as_option().map_or(0.0, |w| w.limit_ma);
            let Some(fill) = fill else {
                continue;
            };
            if limit == 0.0 {
                continue;
            }
            measured.estimate = limits.fills[fill].estimate.clone();
            *held.entry(fill).or_insert(0) += 1;
        }
    }
    for fill in whole.into_iter().chain(layers.iter().map(|(_, k)| *k)) {
        let mut words = limits.fills[fill].clone();
        words.held = held.get(&fill).copied().unwrap_or(0);
        report.estimated.push(words);
    }
    if let Some(whole) = whole {
        let name = &limits.fills[whole].estimate;
        report.estimated_derating = limits.deratings.get(name).copied().unwrap_or(0.0);
    }
}

/// Marks `child` and `field` from `readings` on every wire/cut in
/// `LayerCurrent.over` whose `instance` names a placed child.
fn mark_children(report: &mut ElectromigrationReport, readings: &PoolReadings) {
    for net in &mut report.nets {
        for measured in &mut net.layers {
            for wire in &mut measured.over {
                if wire.instance.is_empty() {
                    continue;
                }
                if let Some(target) = readings.children.get(&wire.instance) {
                    wire.child = target.clone();
                }
                if let Some(field) = readings.child_fields.get(&wire.instance) {
                    wire.field = field.clone();
                }
            }
        }
    }
}
