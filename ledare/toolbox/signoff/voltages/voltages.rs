// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage check's measuring (voltages.py's docstring says what it
//! holds and why), in Rust (proposals/done/layout_in_rust.md, step 16d): the
//! crate `signoff_voltages`, which the check's extension,
//! `ledare.signoff.voltages._voltages`, binds for voltages.py, and which
//! gives every report the bytes that voltages.py gave. Each function is
//! voltages.py's of its name, of the same values in the same order, its
//! NumPy operations NumPy's to the bit (the crate `signoff_numpy`, series.rs);
//! what it refused it refuses in the same order, by its class and its
//! words (`Fault`): the check's own error, a `VoltagesError`; what the
//! report records, pool_measuring.py's `ERRORS`; and what the Python
//! raised.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

use circuit::devices::{self, Kind};
use circuit_rust_proto::ledare::{Device, Package, Polarity, device};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use pdk_rust_proto::ledare::diode_class::Junction;
use pdk_rust_proto::ledare::voltage_figure::Figure;
use pdk_rust_proto::ledare::voltages::Answer;
use pdk_rust_proto::ledare::{
    PassiveVoltages, Pdk, TerminalVoltages, VoltageFigure, VoltageFigures,
    Voltages as VoltagesAnswer,
};
use quantity_rust_proto::ledare::Quantity;
use signoff_readings::pool_measuring::{self, modules, netlist};
use signoff_readings::{
    At, Class, Dict, Failure, PoolPart, PoolReadings, Raised, Readings, Source, VoltageReadings,
    VoltageWaveforms, Voltages, described,
};
use voltages_report_rust_proto::ledare::{
    ForwardBiasStatement, JunctionDiodes, LocalVoltageCause, TimePast, VoltageCause,
    VoltageFinding, VoltagesReport,
};

pub use signoff_devices::series;

use series::Series;

pub use signoff_devices::{Placed, STATIC_RELTOL, TRANSIENT_RELTOL, Terminals, VNTOL, placed};

/// The hazard, its field of `HazardAnswers`.
pub const HAZARD: &str = "voltages";

/// A MOSFET's quantities, in the order that the report lists them, each
/// with the figure of its class's polarity that holds it.
pub const MOSFET: [(&str, &str); 8] = [
    ("V_GS", "gate_source"),
    ("V_GD", "gate_drain"),
    ("V_GB", "gate_body"),
    ("V_DS", "drain_source"),
    ("forward V_SB", "forward_bias"),
    ("forward V_DB", "forward_bias"),
    ("reverse V_SB", "reverse_bias"),
    ("reverse V_DB", "reverse_bias"),
];

/// A resistor's or a capacitor's, across its terminals a and b.
pub const PASSIVE: [(&str, &str); 1] = [("V_AB", "across")];

/// A diode's, across its anode a and its cathode c, either way.
pub const DIODE: [(&str, &str); 1] = [("V_AC", "across")];

/// A class's item of part 1: its figures against the use's highest supply.
pub const SUPPLY: &str = "supply";

/// The field of a MOSFET's figures that holds a body junction's forward
/// bias.
pub const FORWARD_BIAS: &str = "forward_bias";

/// What the check holds, the PDK's devices, by their kinds.
pub const DEVICES: [Kind; 4] = [
    Kind::Mosfet,
    Kind::PdkResistor,
    Kind::PdkCapacitor,
    Kind::PdkDiode,
];

/// The figures of a MOSFET's polarity that the supply bounds, all but the
/// body's forward bias (ledare/spec/conditions.py's `SUPPLY_BOUNDED`).
pub const SUPPLY_BOUNDED: [&str; 5] = [
    "gate_source",
    "gate_drain",
    "gate_body",
    "drain_source",
    "reverse_bias",
];

/// Why the check stopped: its own error (a `VoltagesError`), an error
/// that its report records (pool_measuring.py's `ERRORS`, of the use and
/// the pool), what the Python raised, or what reading the pool failed with
/// in process (`Pool`), which a binding raises again as it is.
#[derive(Debug)]
pub enum Fault<E = Infallible> {
    Voltages(String),
    Reported(String),
    Raised(Raised),
    Pool(E),
}

impl<E> From<Raised> for Fault<E> {
    fn from(raised: Raised) -> Self {
        Fault::Raised(raised)
    }
}

impl<E> From<Failure> for Fault<E> {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Reported(words) => Fault::Reported(words),
            Failure::Raised(raised) => Fault::Raised(raised),
        }
    }
}

impl Fault {
    /// This fault, of a function that reads no pool, as one of a caller's
    /// that does.
    pub fn lift<E>(self) -> Fault<E> {
        match self {
            Fault::Voltages(words) => Fault::Voltages(words),
            Fault::Reported(words) => Fault::Reported(words),
            Fault::Raised(raised) => Fault::Raised(raised),
            Fault::Pool(never) => match never {},
        }
    }
}

type Found<T> = Result<T, Fault>;

fn no_pdk_device(name: &str) -> Fault {
    Fault::Voltages(format!("{name} is no PDK device, which the check holds"))
}

/// How `known_violations` names a quantity of a device or of a class: "M3:
/// V_GS", "core: supply".
pub fn item(name: &str, quantity: &str) -> String {
    format!("{name}: {quantity}")
}

/// "nmos", "pmos", "resistor", "capacitor" or "diode".
pub fn kind(device: &Device) -> Found<&'static str> {
    match &device.kind {
        Some(device::Kind::Mosfet(m)) => Ok(if m.polarity.to_i32() == Polarity::NMOS as i32 {
            "nmos"
        } else {
            "pmos"
        }),
        Some(device::Kind::PdkResistor(_)) => Ok("resistor"),
        Some(device::Kind::PdkCapacitor(_)) => Ok("capacitor"),
        Some(device::Kind::PdkDiode(_)) => Ok("diode"),
        Some(
            device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::VoltageSource(_)
            | device::Kind::CurrentSource(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => Err(no_pdk_device(&device.name)),
    }
}

/// The class that the PDK resolved `device`'s cell from.
pub fn device_class(device: &Device) -> Found<&str> {
    match &device.kind {
        Some(device::Kind::Mosfet(m)) => Ok(&m.device_class),
        Some(device::Kind::PdkResistor(r)) => Ok(&r.device_class),
        Some(device::Kind::PdkCapacitor(c)) => Ok(&c.device_class),
        Some(device::Kind::PdkDiode(d)) => Ok(&d.device_class),
        Some(
            device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::VoltageSource(_)
            | device::Kind::CurrentSource(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => Err(no_pdk_device(&device.name)),
    }
}

/// `devices.kind(device)`: a ValueError of a device without a kind.
fn circuit_kind(device: &Device) -> Result<Kind, Raised> {
    devices::kind(device).ok_or_else(|| {
        Raised::new(
            Class::ValueError,
            format!(
                "device {} has no kind",
                ledare_literals::quoted(&device.name)
            ),
        )
    })
}

/// The quantity of a body junction's forward bias at each terminal that a
/// statement may name.
fn junction_quantity(terminal: &str) -> Result<&'static str, Raised> {
    match terminal {
        "d" => Ok("forward V_DB"),
        "s" => Ok("forward V_SB"),
        _ => Err(Raised::key(terminal)),
    }
}

/// The junctions that `dut`'s modules state their circuits may
/// forward-bias, at every level of its hierarchy, each by its item, with
/// why (voltages.py's `forward_biased`).
pub fn forward_biased(dut: &Package) -> Result<Dict<String, String>, Raised> {
    use circuit_rust_proto::ledare::intent;
    let modules = modules(dut);
    let top = modules
        .get(dut.top.as_str())
        .ok_or_else(|| Raised::key(&dut.top))?;
    let mut found = Dict::new();
    let mut stack: Vec<(&circuit_rust_proto::ledare::Module, Vec<String>, usize)> = Vec::new();
    let mut within: HashSet<&str> = HashSet::new();
    let state = |module: &circuit_rust_proto::ledare::Module,
                 instances: &[String],
                 found: &mut Dict<String, String>|
     -> Result<(), Raised> {
        let mut stated: Dict<(String, String), String> = Dict::new();
        for statement in netlist(module).map_or(&[][..], |n| &n.intents[..]) {
            if let Some(intent::Kind::ForwardBiased(f)) = &statement.kind {
                stated.insert((f.device.clone(), f.terminal.clone()), f.why.clone());
            }
        }
        for ((device, terminal), why) in stated.iter() {
            found.insert(
                item(
                    &signoff_items::device(instances, device),
                    junction_quantity(terminal)?,
                ),
                why.clone(),
            );
        }
        Ok(())
    };
    state(top, &[], &mut found)?;
    within.insert(top.name.as_str());
    stack.push((top, Vec::new(), 0));
    while let Some((module, instances, next)) = stack.last_mut() {
        let inners = netlist(module).map_or(&[][..], |n| &n.instances[..]);
        let Some(inner) = inners.get(*next) else {
            let (done, _, _) = stack.pop().expect("a module being walked");
            within.remove(done.name.as_str());
            continue;
        };
        *next += 1;
        let module = modules
            .get(inner.module.as_str())
            .ok_or_else(|| Raised::key(&inner.module))?;
        if within.contains(module.name.as_str()) {
            return Err(Raised::recursion());
        }
        let mut placed_by = instances.clone();
        placed_by.push(inner.name.clone());
        state(module, &placed_by, &mut found)?;
        within.insert(module.name.as_str());
        stack.push((module, placed_by, 0));
    }
    Ok(found)
}

/// Each quantity as the difference of two terminals' voltages, the first's
/// minus the second's.
fn terminals_of(quantity: &str) -> Result<(&'static str, &'static str), Raised> {
    Ok(match quantity {
        "V_GS" => ("g", "s"),
        "V_GD" => ("g", "d"),
        "V_GB" => ("g", "b"),
        "V_DS" => ("d", "s"),
        "forward V_SB" => ("b", "s"),
        "forward V_DB" => ("b", "d"),
        "reverse V_SB" => ("s", "b"),
        "reverse V_DB" => ("d", "b"),
        "V_AB" => ("a", "b"),
        "V_AC" => ("a", "c"),
        // A quantity of no device, as `_TERMINALS[quantity]` raised.
        _ => return Err(Raised::key(quantity)),
    })
}

/// Whether `quantity` holds a magnitude, whatever the sign.
fn magnitude(quantity: &str) -> bool {
    matches!(
        quantity,
        "V_GS" | "V_GD" | "V_GB" | "V_DS" | "V_AB" | "V_AC"
    )
}

/// The quantities of device `name`, of kind `of`, each with the field of
/// its class's figures that holds it.
fn quantities_of(of: Kind, name: &str) -> Found<&'static [(&'static str, &'static str)]> {
    match of {
        Kind::Mosfet => Ok(&MOSFET),
        Kind::PdkResistor | Kind::PdkCapacitor => Ok(&PASSIVE),
        Kind::PdkDiode => Ok(&DIODE),
        Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs
        | Kind::Switch => Err(no_pdk_device(name)),
    }
}

/// The field of `VoltageFigures` of the figures of the classes of a device
/// of kind `of` (devices.py's `voltage_figures`); None for one that the
/// check doesn't hold.
fn figures_field(of: Kind) -> Option<&'static str> {
    match of {
        Kind::Mosfet => Some("mosfets"),
        Kind::PdkResistor => Some("resistors"),
        Kind::PdkCapacitor => Some("capacitors"),
        Kind::PdkDiode => Some("diodes"),
        Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs
        | Kind::Switch => None,
    }
}

/// Whether the use's highest supply bounds the figure `field` of the class
/// of a device of kind `of`.
fn supply_bounds(of: Kind, field: &str) -> bool {
    match of {
        Kind::Mosfet => SUPPLY_BOUNDED.contains(&field),
        Kind::PdkResistor | Kind::PdkCapacitor | Kind::PdkDiode => true,
        Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs
        | Kind::Switch => false,
    }
}

fn terminal<'a>(volts: &'a Terminals, name: &str) -> Result<&'a Series, Raised> {
    volts
        .get(&name.to_string())
        .ok_or_else(|| Raised::key(name))
}

/// `device`'s quantities at each time, given its terminals' voltages
/// there, `volts`: each a magnitude, a junction's bias 0 where it is biased
/// the other way; in their order (voltages.py's `series_quantities`).
pub fn series_quantities(device: &Device, volts: &Terminals) -> Found<Vec<(&'static str, Series)>> {
    let names = quantities_of(circuit_kind(device)?, &device.name)?;
    let nmos = match &device.kind {
        Some(device::Kind::Mosfet(m)) => m.polarity.to_i32() == Polarity::NMOS as i32,
        _ => true,
    };
    let sign = if nmos { 1.0 } else { -1.0 };
    let mut found = Vec::new();
    for &(quantity, _) in names {
        let (first, second) = terminals_of(quantity)?;
        let difference = series::zip(
            terminal(volts, first)?,
            terminal(volts, second)?,
            signoff_numpy::subtract,
        )?;
        found.push((
            quantity,
            if magnitude(quantity) {
                series::map(&difference, f64::abs)
            } else {
                series::map(&difference, |d| signoff_numpy::maximum(0.0, sign * d))
            },
        ));
    }
    Ok(found)
}

/// `holding.tolerance(reltol, VOLTS, *values)` of series, element by
/// element: `reltol * total + len(values) * VNTOL`, `total` 0.0 plus each
/// value's magnitude in turn, as NumPy broadcasts them.
fn tolerance(reltol: f64, values: &[&Series]) -> Result<Series, Raised> {
    let mut total: Series = vec![0.0];
    for value in values {
        total = series::zip(&total, value, |t, v| t + v.abs())?;
    }
    let count = values.len() as f64;
    Ok(series::map(&total, |t| reltol * t + count * VNTOL))
}

/// How far beyond its figure each of `device`'s quantities may be at each
/// time and still meet it, given its terminals' voltages there (voltages.py's
/// `tolerances`).
pub fn tolerances(
    device: &Device,
    volts: &Terminals,
    reltol: f64,
) -> Found<Vec<(&'static str, Series)>> {
    let names = quantities_of(circuit_kind(device)?, &device.name)?;
    let mut found = Vec::new();
    for &(quantity, _) in names {
        let (first, second) = terminals_of(quantity)?;
        found.push((
            quantity,
            tolerance(reltol, &[terminal(volts, first)?, terminal(volts, second)?])?,
        ));
    }
    Ok(found)
}

/// At each time, whether each of the two terminals whose difference
/// `quantity` is puts it where it is, given their voltages there, at a
/// condition whose supply is `supply_v` (voltages.py's `causing_terminals`).
pub fn causing_terminals(
    quantity: &str,
    volts: &Terminals,
    supply_v: f64,
    reltol: f64,
) -> Found<(Vec<bool>, Vec<bool>)> {
    let (first, second) = terminals_of(quantity)?;
    let first = terminal(volts, first)?;
    let second = terminal(volts, second)?;
    let out = |v: &Series| -> Result<Series, Raised> {
        let above = series::map(v, |x| signoff_numpy::subtract(x, supply_v));
        let below = series::map(v, |x| -x);
        series::zip(&above, &below, signoff_numpy::maximum)
    };
    let out_first = out(first)?;
    let out_second = out(second)?;
    let within_first = tolerance(reltol, &[first])?;
    let within_second = tolerance(reltol, &[second])?;
    let beyond_first = series::zip(&out_first, &within_first, |o, w| o > w)?;
    let beyond_second = series::zip(&out_second, &within_second, |o, w| o > w)?;
    let one = {
        let not_second = series::map(&beyond_second, |b| !b);
        let reach = series::zip(&out_first, &within_first, signoff_numpy::add)?;
        let other = series::zip(&out_second, &within_second, signoff_numpy::subtract)?;
        let farther = series::zip(&reach, &other, |a, b| a >= b)?;
        let either = series::zip(&not_second, &farther, |a, b| a | b)?;
        series::zip(&beyond_first, &either, |a, b| a & b)?
    };
    let two = {
        let not_first = series::map(&beyond_first, |b| !b);
        let reach = series::zip(&out_second, &within_second, signoff_numpy::add)?;
        let other = series::zip(&out_first, &within_first, signoff_numpy::subtract)?;
        let farther = series::zip(&reach, &other, |a, b| a >= b)?;
        let either = series::zip(&not_first, &farther, |a, b| a | b)?;
        series::zip(&beyond_second, &either, |a, b| a & b)?
    };
    Ok((one, two))
}

/// What `findings` keeps of a device at a DC state or an activity's
/// period: where, its terminals' voltages, each quantity's value and
/// tolerance at each time, and the terminals that stand beyond the
/// supplies at any time.
struct Read<'a> {
    at: &'a At,
    terminals: Cow<'a, Terminals>,
    values: Vec<(&'static str, Series)>,
    within: Vec<(&'static str, Series)>,
    outside: HashSet<String>,
}

fn of<'a>(found: &'a [(&'static str, Series)], quantity: &str) -> &'a Series {
    &found
        .iter()
        .find(|(q, _)| *q == quantity)
        .expect("a quantity of the device's")
        .1
}

/// The terminals whose voltages stand beyond the supplies, above `supply_v`
/// or below 0 V, by more than their tolerance at any time (voltages.py's
/// `_outside`).
fn outside(terminals: &Terminals, supply_v: f64, reltol: f64) -> Result<HashSet<String>, Raised> {
    let mut found = HashSet::new();
    for (name, v) in terminals.iter() {
        let above = series::map(v, |x| signoff_numpy::subtract(x, supply_v));
        let below = series::map(v, |x| -x);
        let out = series::zip(&above, &below, signoff_numpy::maximum)?;
        let within = tolerance(reltol, &[v])?;
        if series::zip(&out, &within, |o, w| o > w)?
            .into_iter()
            .any(|b| b)
        {
            found.insert(name.clone());
        }
    }
    Ok(found)
}

struct CauseFurthest {
    beyond_v: f64,
    volts: f64,
    local_node: String,
    on_port: bool,
    local: HashMap<String, (bool, f64, f64)>,
}

/// The nodes that may put `device`'s `quantity` where it is worst
/// (voltages.py's `_causes`).
fn causes(
    device: &Placed,
    quantity: &str,
    floor: f64,
    read: &[Read<'_>],
    supplies: &Dict<String, f64>,
    reltol: f64,
) -> Found<Vec<VoltageCause>> {
    let (a, b) = terminals_of(quantity)?;
    let pair = [a, b];
    let mut furthest: Dict<String, CauseFurthest> = Dict::new();
    for reading in read {
        if !pair.iter().any(|t| reading.outside.contains(*t)) {
            continue;
        }
        let near = series::zip(
            of(&reading.values, quantity),
            of(&reading.within, quantity),
            signoff_numpy::add,
        )?;
        let near: Vec<bool> = series::map(&near, |x| x >= floor);
        if !near.iter().any(|&n| n) {
            continue;
        }
        let supply_v = *supplies
            .get(&reading.at.condition)
            .ok_or_else(|| Raised::key(&reading.at.condition))?;
        let mut volts: Terminals = Dict::new();
        for t in pair {
            volts.insert(
                t.to_string(),
                series::masked(terminal(&reading.terminals, t)?, &near)?,
            );
        }
        let (first, second) = causing_terminals(quantity, &volts, supply_v, reltol)?;
        for (t, puts) in pair.into_iter().zip([first, second]) {
            let there = series::masked(terminal(&volts, t)?, &puts)?;
            if there.is_empty() {
                continue;
            }
            let above = series::map(&there, |x| signoff_numpy::subtract(x, supply_v));
            let below = series::map(&there, |x| -x);
            let out = series::zip(&above, &below, signoff_numpy::maximum)?;
            let k = series::argmax(&out)?;
            let terminal_key = t.to_string();
            let node = device
                .nets
                .get(&terminal_key)
                .ok_or_else(|| Raised::key(t))?
                .clone();
            let (local_node, on_port) = if device.instances.is_empty() {
                (String::new(), false)
            } else {
                device
                    .local_nets
                    .get(&terminal_key)
                    .cloned()
                    .unwrap_or_default()
            };
            match furthest.get_mut(&node) {
                None => {
                    let mut local = HashMap::new();
                    if !local_node.is_empty() {
                        local.insert(local_node.clone(), (on_port, out[k], there[k]));
                    }
                    furthest.insert(
                        node,
                        CauseFurthest {
                            beyond_v: out[k],
                            volts: there[k],
                            local_node,
                            on_port,
                            local,
                        },
                    );
                }
                Some(existing) => {
                    if out[k] > existing.beyond_v {
                        existing.beyond_v = out[k];
                        existing.volts = there[k];
                        existing.local_node = local_node.clone();
                        existing.on_port = on_port;
                    }
                    if !local_node.is_empty() {
                        let farther_local = match existing.local.get(&local_node) {
                            None => true,
                            Some(&(_, lo, _)) => out[k] > lo,
                        };
                        if farther_local {
                            existing
                                .local
                                .insert(local_node, (on_port, out[k], there[k]));
                        }
                    }
                }
            }
        }
    }
    let mut nodes: Vec<_> = furthest.iter().collect();
    nodes.sort_by(|x, y| x.0.cmp(y.0));
    Ok(nodes
        .into_iter()
        .map(|(node, entry)| {
            let mut local_causes: Vec<LocalVoltageCause> = entry
                .local
                .iter()
                .map(|(lnode, &(on_port, beyond_v, volts))| LocalVoltageCause {
                    node: lnode.clone(),
                    on_port,
                    beyond_v,
                    volts,
                    ..Default::default()
                })
                .collect();
            local_causes.sort_by(|x, y| x.node.cmp(&y.node));
            VoltageCause {
                node: node.clone(),
                beyond_v: entry.beyond_v,
                volts: entry.volts,
                local_node: entry.local_node.clone(),
                on_port: entry.on_port,
                local_causes,
                ..Default::default()
            }
        })
        .collect())
}

/// The time, in seconds, at which `excess`, a quantity less its tolerance
/// and its figure at each of `times`, is above 0: linear between the
/// times, each excursion summed, as NumPy summed it (voltages.py's
/// `time_past`).
pub fn time_past(times: &[f64], excess: &[f64]) -> Found<f64> {
    let first = &excess[..excess.len().saturating_sub(1)];
    let second = if excess.is_empty() {
        excess
    } else {
        &excess[1..]
    };
    let steps = series::diff(times);
    let first_above = series::map(first, |x| x > 0.0);
    let second_above = series::map(second, |x| x > 0.0);
    let within = series::zip(&first_above, &second_above, |a, b| a & b)?;
    let crossing = series::zip(&first_above, &second_above, |a, b| a != b)?;
    let span = series::zip(
        &series::map(first, f64::abs),
        &series::map(second, f64::abs),
        |a, b| a + b,
    )?;
    let larger = series::zip(first, second, signoff_numpy::maximum)?;
    let share = series::divide_where(&larger, &span, &crossing)?;
    let whole = series::choose(&within, &steps, 0.0)?;
    let parts = series::zip(&steps, &share, signoff_numpy::multiply)?;
    let crossed = series::choose(&crossing, &parts, 0.0)?;
    let total = series::zip(&whole, &crossed, signoff_numpy::add)?;
    Ok(signoff_numpy::sum(&total))
}

/// The figures of class `name` for a device of the circuit's kind
/// `which`, of kind `of` as the report names it: a MOSFET's of its
/// polarity (voltages.py's `_class_figures`).
enum ClassFigures<'a> {
    Terminal(&'a TerminalVoltages),
    Passive(&'a PassiveVoltages),
}

impl ClassFigures<'_> {
    /// `getattr(found, field)`: a figure that the descriptor leaves unset
    /// an empty one.
    fn figure(&self, field: &str) -> VoltageFigure {
        let figure = match self {
            ClassFigures::Terminal(t) => match field {
                "gate_source" => &t.gate_source,
                "gate_drain" => &t.gate_drain,
                "gate_body" => &t.gate_body,
                "drain_source" => &t.drain_source,
                "forward_bias" => &t.forward_bias,
                "reverse_bias" => &t.reverse_bias,
                _ => unreachable!("no figure {field}"),
            },
            ClassFigures::Passive(p) => match field {
                "across" => &p.across,
                _ => unreachable!("no figure {field}"),
            },
        };
        figure.as_option().cloned().unwrap_or_default()
    }
}

fn passives<'a>(limits: &'a VoltageFigures, field: &str) -> &'a [PassiveVoltages] {
    match field {
        "resistors" => &limits.resistors,
        "capacitors" => &limits.capacitors,
        "diodes" => &limits.diodes,
        _ => &[],
    }
}

fn class_figures<'a>(
    limits: &'a VoltageFigures,
    which: Kind,
    of: &str,
    name: &str,
) -> Found<ClassFigures<'a>> {
    match which {
        Kind::Mosfet => {
            if let Some(mosfets) = limits.mosfets.iter().find(|m| m.device_class == name) {
                let polarity = if of == "nmos" {
                    &mosfets.nmos
                } else {
                    &mosfets.pmos
                };
                if let Some(found) = polarity.as_option() {
                    return Ok(ClassFigures::Terminal(found));
                }
            }
        }
        Kind::PdkResistor | Kind::PdkCapacitor | Kind::PdkDiode => {
            let field = figures_field(which).expect("a passive's figures");
            if let Some(found) = passives(limits, field)
                .iter()
                .find(|p| p.device_class == name)
            {
                return Ok(ClassFigures::Passive(found));
            }
        }
        Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs
        | Kind::Switch => {}
    }
    Err(Fault::Voltages(format!(
        "the descriptor gives no voltage figures of class {name}'s {of} (signoff.voltages)"
    )))
}

/// The figure that holds each of `device`'s quantities, by quantity
/// (voltages.py's `figures`).
pub fn figures(
    limits: &VoltageFigures,
    device: &Device,
) -> Found<Vec<(&'static str, VoltageFigure)>> {
    let of = kind(device)?;
    let which = circuit_kind(device)?;
    let found = class_figures(limits, which, of, device_class(device)?)?;
    Ok(quantities_of(which, &device.name)?
        .iter()
        .map(|&(quantity, field)| (quantity, found.figure(field)))
        .collect())
}

fn volts_of(quantity: &Quantity) -> Result<f64, Raised> {
    quantity::value_in(quantity, "V").map_err(|e| Raised::new(Class::QuantityError, e.to_string()))
}

fn at_most(figure: &VoltageFigure) -> Option<&Quantity> {
    match &figure.figure {
        Some(Figure::AtMost(q)) => Some(q),
        _ => None,
    }
}

fn unchecked_reason(figure: &VoltageFigure) -> &str {
    match &figure.figure {
        Some(Figure::Unchecked(u)) => &u.reason,
        _ => "",
    }
}

/// Holds `found`'s value to `figure`: its limit, their ratio and whether
/// it is over it, where `beyond_v` is beyond the limit, or why the source
/// gives none (voltages.py's `held`).
pub fn held(
    found: &mut VoltageFinding,
    figure: &VoltageFigure,
    what: &str,
    beyond_v: f64,
    source: &str,
) -> Found<()> {
    match &figure.figure {
        Some(Figure::Unchecked(u)) => {
            found.unchecked = u.reason.clone();
            return Ok(());
        }
        Some(Figure::AtMost(_)) => {}
        None => {
            return Err(Fault::Voltages(format!(
                "the descriptor gives no figure of {what}, nor why"
            )));
        }
    }
    let origin = if figure.source.is_empty() {
        source
    } else {
        &figure.source
    };
    if !origin.is_empty() {
        found.sources.push(origin.to_string());
    }
    let limit = volts_of(at_most(figure).expect("an at_most"))?;
    let holds = signoff_holding::held(&found.volts, limit, &beyond_v)
        .unwrap_or_else(|never| match never {});
    found.beyond_v = beyond_v;
    found.limit_v = holds.limit;
    found.ratio = holds.ratio;
    found.over = holds.over;
    Ok(())
}

/// Part 1: `supply_v`, the use's highest supply, against each class of
/// `devices`, in the descriptor's order (voltages.py's `supply_findings`).
pub fn supply_findings(
    limits: &VoltageFigures,
    devices: &[&Device],
    supply_v: f64,
    source: &str,
) -> Found<Vec<VoltageFinding>> {
    // The kinds of device of each class, as the report names them, with
    // the circuit's, by the field of the class's figures and the class.
    let mut used: Dict<(Option<&'static str>, String), Dict<&'static str, Kind>> = Dict::new();
    for device in devices {
        let of = kind(device)?;
        let which = circuit_kind(device)?;
        let key = (figures_field(which), device_class(device)?.to_string());
        if !used.contains(&key) {
            used.insert(key.clone(), Dict::new());
        }
        used.get_mut(&key).expect("a class used").insert(of, which);
    }
    let mut found = Vec::new();
    let mut groups: Vec<&'static str> = Vec::new();
    for k in DEVICES {
        if let Some(group) = figures_field(k)
            && !groups.contains(&group)
        {
            groups.push(group);
        }
    }
    for group in groups {
        let named: Vec<&str> = match group {
            "mosfets" => limits
                .mosfets
                .iter()
                .map(|m| m.device_class.as_str())
                .collect(),
            _ => passives(limits, group)
                .iter()
                .map(|p| p.device_class.as_str())
                .collect(),
        };
        let mut stray: Vec<&str> = used
            .keys()
            .filter(|(g, name)| *g == Some(group) && !named.contains(&name.as_str()))
            .map(|(_, name)| name.as_str())
            .collect();
        stray.sort();
        if !stray.is_empty() {
            return Err(Fault::Voltages(format!(
                "the descriptor gives no voltage figures of class {} (signoff.voltages)",
                stray.join(", ")
            )));
        }
        for name in named {
            let Some(kinds) = used.get(&(Some(group), name.to_string())) else {
                continue;
            };
            let mut bounded: Vec<(&'static str, VoltageFigure)> = Vec::new();
            let mut sorted: Vec<(&&'static str, &Kind)> = kinds.iter().collect();
            sorted.sort_by(|x, y| x.0.cmp(y.0));
            for (&of, &which) in sorted {
                let figures_of = class_figures(limits, which, of, name)?;
                for &(quantity, field) in quantities_of(which, name)? {
                    if supply_bounds(which, field) {
                        bounded.push((quantity, figures_of.figure(field)));
                    }
                }
            }
            let mut finding = VoltageFinding {
                item: item(name, SUPPLY),
                device: name.to_string(),
                device_class: name.to_string(),
                quantity: SUPPLY.to_string(),
                volts: supply_v,
                ..Default::default()
            };
            let mut given: Vec<(&'static str, f64)> = Vec::new();
            for (quantity, figure) in &bounded {
                if let Some(q) = at_most(figure) {
                    given.push((quantity, volts_of(q)?));
                }
            }
            if given.is_empty() {
                let mut reasons: Vec<&str> =
                    bounded.iter().map(|(_, f)| unchecked_reason(f)).collect();
                reasons.sort();
                reasons.dedup();
                finding.unchecked = reasons.join("; ");
            } else {
                // Python's min: the first of the least, by `<`.
                let mut least = given[0].1;
                for &(_, volts) in &given[1..] {
                    if volts < least {
                        least = volts;
                    }
                }
                for &(quantity, volts) in &given {
                    if volts == least && !finding.bound.iter().any(|b| b == quantity) {
                        finding.bound.push(quantity.to_string());
                    }
                }
                // The supply is held as a node at it against ground, as it
                // bounds the differences of the states' nodes.
                let tolerance =
                    signoff_holding::tolerance(&STATIC_RELTOL, &[supply_v, 0.0], || Ok(VNTOL))
                        .unwrap_or_else(|never| match never {});
                let figure = VoltageFigure {
                    figure: Some(Figure::AtMost(Box::new(Quantity {
                        value: Some(least),
                        unit: Some("V".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                };
                held(
                    &mut finding,
                    &figure,
                    &format!("class {name}"),
                    signoff_numpy::subtract(supply_v, tolerance),
                    "",
                )?;
                let mut sources: Vec<String> = Vec::new();
                for (_, figure) in &bounded {
                    let Some(q) = at_most(figure) else { continue };
                    let origin = if figure.source.is_empty() {
                        source
                    } else {
                        &figure.source
                    };
                    if volts_of(q)? == least
                        && !origin.is_empty()
                        && !sources.iter().any(|s| s == origin)
                    {
                        sources.push(origin.to_string());
                    }
                }
                finding.sources.extend(sources);
            }
            found.push(finding);
        }
    }
    Ok(found)
}

/// What gives a period's device's waveforms where the check reads them
/// (`Source::At`): of the reading's and the device's indices.
pub type Fetch<'a, E> = dyn Fn(usize, usize) -> Result<Terminals, Fault<E>> + 'a;

/// A fetch of readings whose waveforms are all held (`Source::Owned`).
fn held_only(_: usize, _: usize) -> Found<Terminals> {
    Ok(Dict::new())
}

/// Each of `devices`, whose terminals' voltages `readings` keys by its
/// name in the block's flat netlist, each period's fetched by `fetch`
/// where it isn't held: each of its quantities' worst over every time of
/// `readings`, against its class's figure (voltages.py's `_findings`). It
/// holds one device's waveforms at a time.
#[allow(clippy::too_many_arguments)]
pub fn findings<E>(
    limits: &VoltageFigures,
    devices: &[Placed],
    readings: &Dict<At, VoltageWaveforms>,
    fetch: &Fetch<'_, E>,
    supplies: &Dict<String, f64>,
    reltol: f64,
    timed: bool,
    source: &str,
) -> Result<Vec<VoltageFinding>, Fault<E>> {
    let mut found = Vec::new();
    for device in devices {
        let named = signoff_items::device(&device.instances, &device.device.name);
        let holding_figures = figures(limits, &device.device).map_err(Fault::lift)?;
        let mut read: Vec<Read<'_>> = Vec::new();
        let mut worst: Dict<&'static str, (f64, f64, At, f64)> = Dict::new();
        let mut beyond: HashMap<&'static str, f64> = HashMap::new();
        let mut past: HashMap<&'static str, (f64, f64, At)> = HashMap::new();
        for (at, reading) in readings.iter() {
            let held = reading.volts.get(&device.flat).ok_or_else(|| {
                Fault::Voltages(format!(
                    "{} gives no voltages of {named}'s terminals",
                    at.describe()
                ))
            })?;
            let terminals: Cow<'_, Terminals> = match held {
                Source::Owned(terminals) => Cow::Borrowed(terminals),
                Source::At { reading, device } => Cow::Owned(fetch(*reading, *device)?),
            };
            let values = series_quantities(&device.device, &terminals).map_err(Fault::lift)?;
            let within = tolerances(&device.device, &terminals, reltol).map_err(Fault::lift)?;
            let supply_v = *supplies
                .get(&at.condition)
                .ok_or_else(|| Raised::key(&at.condition))?;
            let outside = outside(&terminals, supply_v, reltol)?;
            for (quantity, series) in &values {
                let k = series::argmax(series)?;
                let worse = match worst.get(quantity) {
                    None => true,
                    Some(&(value, _, _, _)) => series[k] > value,
                };
                if worse {
                    let tolerance = of(&within, quantity);
                    let t = series::index(tolerance.len(), k as isize)?;
                    let late = series::index(reading.times.len(), k as isize)?;
                    let start = series::index(reading.times.len(), 0)?;
                    worst.insert(
                        *quantity,
                        (
                            series[k],
                            tolerance[t],
                            at.clone(),
                            signoff_numpy::subtract(reading.times[late], reading.times[start]),
                        ),
                    );
                }
                let excess = series::zip(series, of(&within, quantity), signoff_numpy::subtract)?;
                let most = series::max(&excess)?;
                let so_far = beyond.get(quantity).copied().unwrap_or(f64::NEG_INFINITY);
                beyond.insert(*quantity, if most > so_far { most } else { so_far });
                let figure = &holding_figures
                    .iter()
                    .find(|(q, _)| q == quantity)
                    .expect("a figure of each quantity")
                    .1;
                if timed && let Some(q) = at_most(figure) {
                    let limit = volts_of(q)?;
                    let over = series::map(&excess, |x| signoff_numpy::subtract(x, limit));
                    let seconds = time_past(&reading.times, &over).map_err(Fault::lift)?;
                    let last = series::index(reading.times.len(), -1)?;
                    let first = series::index(reading.times.len(), 0)?;
                    let period = signoff_numpy::subtract(reading.times[last], reading.times[first]);
                    if period == 0.0 {
                        return Err(Fault::Raised(Raised::new(
                            Class::ZeroDivisionError,
                            "float division by zero",
                        )));
                    }
                    let fraction = signoff_numpy::divide(seconds, period);
                    let longer = match past.get(quantity) {
                        None => true,
                        Some(&(f, _, _)) => fraction > f,
                    };
                    if longer {
                        past.insert(*quantity, (fraction, seconds, at.clone()));
                    }
                }
            }
            read.push(Read {
                at,
                terminals,
                values,
                within,
                outside,
            });
        }
        let (instance, local_device) = match device.instances.split_first() {
            Some((first, rest)) => (
                first.clone(),
                signoff_items::device(rest, &device.device.name),
            ),
            None => (String::new(), String::new()),
        };
        for (quantity, (value, tolerance_v, at, into)) in worst.iter() {
            let class = device_class(&device.device)
                .map_err(Fault::lift)?
                .to_string();
            let local_item = if instance.is_empty() {
                String::new()
            } else {
                item(&local_device, quantity)
            };
            let mut finding = VoltageFinding {
                item: item(&named, quantity),
                device: named.clone(),
                device_class: class.clone(),
                kind: kind(&device.device).map_err(Fault::lift)?.to_string(),
                quantity: quantity.to_string(),
                volts: *value,
                state: at.state.clone(),
                condition: at.condition.clone(),
                causes: causes(
                    device,
                    quantity,
                    signoff_numpy::subtract(*value, *tolerance_v),
                    &read,
                    supplies,
                    reltol,
                )
                .map_err(Fault::lift)?,
                instance: instance.clone(),
                local_device: local_device.clone(),
                local_item,
                ..Default::default()
            };
            if timed {
                finding.time_s = Some(*into);
            }
            let figure = &holding_figures
                .iter()
                .find(|(q, _)| q == quantity)
                .expect("a figure of each quantity")
                .1;
            held(
                &mut finding,
                figure,
                &format!("class {class}'s {quantity}"),
                beyond[quantity],
                source,
            )
            .map_err(Fault::lift)?;
            if finding.over
                && let Some((fraction, seconds, where_)) = past.get(quantity)
            {
                finding.past = buffa::MessageField::some(TimePast {
                    fraction: *fraction,
                    seconds: *seconds,
                    state: where_.state.clone(),
                    condition: where_.condition.clone(),
                    ..Default::default()
                });
            }
            found.push(finding);
        }
    }
    Ok(found)
}

/// Part 2: each of `devices`, each of its quantities' worst at `states`,
/// each a series of one time, within the held devices' `Op`'s tolerance
/// (voltages.py's `terminal_findings`).
pub fn terminal_findings(
    limits: &VoltageFigures,
    devices: &[Placed],
    states: &Dict<At, Voltages>,
    supplies: &Dict<String, f64>,
    source: &str,
) -> Found<Vec<VoltageFinding>> {
    let held: Dict<At, VoltageWaveforms> = states
        .iter()
        .map(|(at, state)| {
            (
                at.clone(),
                VoltageWaveforms {
                    times: vec![0.0],
                    volts: state
                        .iter()
                        .map(|(name, volts)| {
                            (
                                name.to_string(),
                                Source::Owned(
                                    volts
                                        .iter()
                                        .map(|(t, v)| (t.to_string(), vec![v]))
                                        .collect(),
                                ),
                            )
                        })
                        .collect(),
                },
            )
        })
        .collect();
    findings(
        limits,
        devices,
        &held,
        &held_only,
        supplies,
        STATIC_RELTOL,
        false,
        source,
    )
}

/// Part 3: each of `devices`, each of its quantities' worst over every time
/// of `periods`, whose waveforms `fetch` gives where they aren't held,
/// within the transient's tolerance at each time (voltages.py's
/// `transient_findings`).
pub fn transient_findings<E>(
    limits: &VoltageFigures,
    devices: &[Placed],
    periods: &Dict<At, VoltageWaveforms>,
    fetch: &Fetch<'_, E>,
    supplies: &Dict<String, f64>,
    source: &str,
) -> Result<Vec<VoltageFinding>, Fault<E>> {
    findings(
        limits,
        devices,
        periods,
        fetch,
        supplies,
        TRANSIENT_RELTOL,
        true,
        source,
    )
}

/// What the check measures of a block's devices: part 1's findings, part
/// 2's and part 3's (voltages.py's `Measured`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measured {
    pub supplies: Vec<VoltageFinding>,
    pub terminals: Vec<VoltageFinding>,
    pub transients: Vec<VoltageFinding>,
}

/// Parts 1 to 3 of `devices`: first the use's highest supply against each
/// class, held to the PDK's own figures, `own`, which needs no reading,
/// then, from what `read` gives, the readings and what fetches their
/// periods' waveforms, each device's terminals at the DC states and over
/// the activities' periods, held to `limits` (voltages.py's
/// `measure_devices`).
#[allow(clippy::too_many_arguments)]
pub fn measure_devices<E, F>(
    own: &VoltageFigures,
    limits: &VoltageFigures,
    devices: &[Placed],
    read: impl FnOnce() -> Result<(VoltageReadings, F), Fault<E>>,
    supply_v: f64,
    supplies: &Dict<String, f64>,
    source: &str,
) -> Result<Measured, Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
{
    let all: Vec<&Device> = devices.iter().map(|d| &d.device).collect();
    let found = supply_findings(own, &all, supply_v, source).map_err(Fault::lift)?;
    let (readings, fetch) = read()?;
    Ok(Measured {
        supplies: found,
        terminals: if readings.states.is_empty() {
            Vec::new()
        } else {
            terminal_findings(limits, devices, &readings.states, supplies, source)
                .map_err(Fault::lift)?
        },
        transients: if readings.periods.is_empty() {
            Vec::new()
        } else {
            transient_findings(limits, devices, &readings.periods, &fetch, supplies, source)?
        },
    })
}

/// The class and polarity of the MOSFET whose junction with its body is
/// `diode_class`'s own, as the check's figures are keyed: ("core", "nmos")
/// (voltages.py's `junction`).
pub fn junction(pdk: &Pdk, diode_class: &str) -> Found<(String, &'static str)> {
    for found in &pdk.diode_classes {
        if found.name != diode_class {
            continue;
        }
        let polarity = match found.junction.to_i32() {
            j if j == Junction::N_IN_SUBSTRATE as i32 => "nmos",
            j if j == Junction::P_IN_NWELL as i32 => "pmos",
            _ => {
                return Err(Fault::Voltages(format!(
                    "{}'s diode class {diode_class} states no junction (DiodeClass.junction)",
                    pdk.name
                )));
            }
        };
        if !pdk
            .device_classes
            .iter()
            .any(|c| c.name == found.junction_class)
        {
            return Err(Fault::Voltages(format!(
                "{}'s diode class {diode_class} names no device class whose junction its own \
                 is (DiodeClass.junction_class: {})",
                pdk.name,
                ledare_literals::quoted(&found.junction_class)
            )));
        }
        return Ok((found.junction_class.clone(), polarity));
    }
    Err(Fault::Voltages(format!(
        "{} has no diode class {diode_class}",
        pdk.name
    )))
}

/// A junction as a figure of the check is keyed, and an override names
/// it: "core: nmos".
pub fn junction_key(class: &str, polarity: &str) -> String {
    format!("{class}: {polarity}")
}

/// How many of `devices` are diodes of each junction, by its key.
pub fn junction_diodes(pdk: &Pdk, devices: &[Placed]) -> Found<Dict<String, i64>> {
    let mut found: Dict<String, i64> = Dict::new();
    for placed in devices {
        if kind(&placed.device)? == "diode" {
            let (class, polarity) = junction(pdk, device_class(&placed.device)?)?;
            let key = junction_key(&class, polarity);
            let count = found.get(&key).copied().unwrap_or(0);
            found.insert(key, count + 1);
        }
    }
    Ok(found)
}

/// The field of a class's figures that holds `quantity`, of the MOSFET's,
/// the passives' and the diodes' quantities; None of the supply's.
fn field_of(quantity: &str) -> Option<&'static str> {
    MOSFET
        .iter()
        .chain(PASSIVE.iter())
        .chain(DIODE.iter())
        .rev()
        .find(|(q, _)| *q == quantity)
        .map(|(_, field)| *field)
}

/// Whether the figure that `fill` filled holds `found` (voltages.py's
/// `_holds`).
fn holds(fill: &EstimatedFigure, found: &VoltageFinding) -> bool {
    let (class, polarity) = fill.figure.split_once(": ").unwrap_or((&fill.figure, ""));
    found.device_class == class
        && (polarity.is_empty() || found.kind == polarity)
        && field_of(&found.quantity) == Some(fill.field.as_str())
}

/// The voltage check's configuration, as `VoltagesConfig` holds it
/// (`ledare/signoff/voltages/voltages_config.proto`): the PDK's own `Voltages`
/// (which Part 1 holds supplies to), the estimate-filled `Voltages` (which
/// Parts 2 and 3 and `diode_bias` hold devices to), and the record of each
/// fill.
pub struct Filled<'a> {
    pub own: &'a VoltagesAnswer,
    pub answers: &'a VoltagesAnswer,
    pub fills: Vec<&'a EstimatedFigure>,
}

/// The field of `answer`'s oneof that it sets, by its name; None where it
/// sets none.
pub fn answer_kind(answer: &VoltagesAnswer) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// Whether `limits` sets none of its fields, as `ListFields()` finds none
/// where figures.py's `required` asks it: fields that the schema lacks, a
/// newer one's, are unknown to it, and aren't figures. A field added to the
/// schema fails to compile here until it is judged.
pub fn no_figures(limits: &VoltageFigures) -> bool {
    let VoltageFigures {
        kind,
        mosfets,
        resistors,
        capacitors,
        diodes,
        __buffa_unknown_fields: _,
    } = limits;
    *kind == VoltageFigures::default().kind
        && mosfets.is_empty()
        && resistors.is_empty()
        && capacitors.is_empty()
        && diodes.is_empty()
}

/// `answer.limits`: an empty one where it answers otherwise.
pub fn limits_of(answer: &VoltagesAnswer) -> VoltageFigures {
    match &answer.answer {
        Some(Answer::Limits(limits)) => (**limits).clone(),
        _ => VoltageFigures::default(),
    }
}

/// Where a check reads late what voltages.py and diode_bias.py read only
/// where they measured, as a sweep or a test may build it in process: the
/// pool's part (`pool`), with what fetches its periods' devices'
/// waveforms; the block under test (`dut`), at each point where the
/// Python read the readings' `dut`; and the whole record of the `k`th fill
/// of `Filled::fills` (`record`), where the Python put it in words
/// (check_estimates.py's `Fill.record`, which refuses an estimate's words
/// there). Of a file's readings and answers, each is the file's.
pub struct Late<P, D, R> {
    pub pool: P,
    pub dut: D,
    pub record: R,
}

/// The report that `target`'s action writes of the circuit `package`,
/// whose spec and pool it reads in `readings`, on `pdk`, what it reads
/// late read where it reads it by `late`, with what the descriptor leaves
/// out filled from Ledare's estimates where `filled` gives them
/// (voltages.py's `measure_target`, whose docstring says what it records
/// and when). Fails as the Python raised; the pool's own error, as `pool`
/// gives it.
pub fn measure_target<'d, E, F, P, D, R>(
    package: &Package,
    pdk: &Pdk,
    readings: &PoolReadings,
    late: Late<P, D, R>,
    target: &str,
    filled: Option<&Filled<'_>>,
) -> Result<VoltagesReport, Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
    P: FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
    R: Fn(usize) -> Result<EstimatedFigure, Fault<E>>,
{
    let readings = Readings(readings);
    let mut report = VoltagesReport {
        cell: package.top.clone(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let declared = pool_measuring::declared(&readings);
    report.declared = declared.declared.clone();
    report.no_operating_point = declared.no_operating_point.clone();
    report.no_activity = declared.no_activity.clone();
    let empty = VoltagesAnswer::default();
    let (own, answer) = match filled {
        Some(filled) => (filled.own, filled.answers),
        None => {
            let own = pdk
                .signoff
                .as_option()
                .and_then(|s| s.voltages.as_option())
                .unwrap_or(&empty);
            (own, own)
        }
    };
    report.device_count = pool_measuring::count(package, &DEVICES)?.int32()?;
    // Every estimate's words kept, though nothing is measured, so that a
    // stale decline or override has a scope.
    let mut fills: Vec<&EstimatedFigure> = Vec::new();
    for (k, fill) in filled.map_or(&[][..], |f| &f.fills[..]).iter().enumerate() {
        if fill.hazard == HAZARD {
            fills.push(fill);
            report.estimated.push(EstimatedFigure {
                held: 0,
                ..(late.record)(k)?
            });
        }
    }
    let reason = match &answer.answer {
        Some(Answer::Unchecked(u)) => u.reason.as_str(),
        _ => "",
    };
    let (unanswered, why) = pool_measuring::unchecked(
        &declared,
        readings.given(),
        &pdk.name,
        answer_kind(answer),
        reason,
        target,
        report.device_count != 0,
    );
    report.unanswered = unanswered;
    report.unchecked = why;
    if !report.unchecked.is_empty() {
        return Ok(report);
    }
    let limits = limits_of(answer);
    report.kind = limits.kind;
    report.source = answer.source.clone();
    match measured(
        &mut report,
        pdk,
        &readings,
        late.pool,
        &late.dut,
        target,
        &limits,
        own,
        answer,
        &fills,
    ) {
        Ok(()) => Ok(report),
        Err(Fault::Voltages(words) | Fault::Reported(words)) => {
            // What the block's use, its circuit or the PDK's descriptor
            // gives the check that it can't take.
            report.supplies.clear();
            report.terminals.clear();
            report.transients.clear();
            for estimate in &mut report.estimated {
                estimate.held = 0;
            }
            report.junction_diodes.clear();
            report.forward_biased.clear();
            report.error = words;
            Ok(report)
        }
        Err(other) => Err(other),
    }
}

/// `measure_target`'s measuring, within its `try`, into `report`.
#[allow(clippy::too_many_arguments)]
fn measured<'d, E, F>(
    report: &mut VoltagesReport,
    pdk: &Pdk,
    readings: &Readings<'_>,
    pool: impl FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    dut: &impl Fn() -> Result<Cow<'d, Package>, Fault<E>>,
    target: &str,
    limits: &VoltageFigures,
    own: &VoltagesAnswer,
    answer: &VoltagesAnswer,
    fills: &[&EstimatedFigure],
) -> Result<(), Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
{
    let empty_limits = answer_kind(answer) == Some("limits") && no_figures(limits);
    figures::required(&pdk.name, HAZARD, answer_kind(answer), empty_limits)
        .map_err(Fault::Voltages)?;
    if report.device_count == 0 {
        // Nothing at risk, and so nothing to read or simulate, once the
        // answer is one that the check can hold.
        return Ok(());
    }
    report.activities = readings
        .activities()
        .into_iter()
        .map(str::to_string)
        .collect();
    let tech = tech::Tech::new(pdk.clone()).map_err(signoff_readings::tech_failure)?;
    let conditions = readings.conditions(&tech, target, pdk)?;
    report.conditions = described(&conditions);
    let Some(first) = conditions.first() else {
        return Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "max() iterable argument is empty",
        )));
    };
    let mut supply_v = first.vdd;
    for condition in &conditions[1..] {
        if condition.vdd > supply_v {
            supply_v = condition.vdd;
        }
    }
    report.supply_v = supply_v;
    let devices = placed(&*dut()?)?;
    let supplies: Dict<String, f64> = conditions
        .iter()
        .map(|c| (c.described.clone(), c.vdd))
        .collect();
    let own_limits = limits_of(own);
    let states = readings.states();
    let read = || -> Result<(VoltageReadings, F), Fault<E>> {
        // The pool's readings, the DC states read recorded first.
        report.states = states.iter().map(|s| s.to_string()).collect();
        let (part, fetch) = pool()?;
        signoff_readings::pool_part(&part)?;
        Ok((signoff_readings::voltages(part)?, fetch))
    };
    let found = measure_devices(
        &own_limits,
        limits,
        &devices,
        read,
        supply_v,
        &supplies,
        &own.source,
    )?;
    report.supplies.extend(found.supplies);
    report.terminals.extend(found.terminals);
    report.transients.extend(found.transients);
    // Mark `child` and `field` from `PoolReadings` on `terminals` and
    // `transients` (never on `supplies`, which belong to the parent's use).
    for finding in report
        .terminals
        .iter_mut()
        .chain(report.transients.iter_mut())
    {
        if finding.instance.is_empty() {
            continue;
        }
        if let Some(target) = readings.0.children.get(&finding.instance) {
            finding.child = target.clone();
        }
        if let Some(field) = readings.0.child_fields.get(&finding.instance) {
            finding.field = field.clone();
        }
    }
    // On a PDK that marks a diffusion that its circuit may forward-bias,
    // the block's statements of its junctions.
    if let Some(layout) = pdk
        .layout
        .as_option()
        .filter(|l| !l.latchup_mark.is_empty())
    {
        report.latchup_marked = true;
        report.latchup_mark_source = layout.latchup_mark_source.clone();
        let mut stated: Vec<(String, String)> = forward_biased(&*dut()?)?
            .iter()
            .map(|(item, why)| (item.clone(), why.clone()))
            .collect();
        stated.sort();
        report
            .forward_biased
            .extend(stated.into_iter().map(|(item, why)| ForwardBiasStatement {
                item,
                why,
                ..Default::default()
            }));
    }
    let diodes = junction_diodes(pdk, &devices).map_err(Fault::lift)?;
    for (k, fill) in fills.iter().enumerate() {
        let held = report
            .terminals
            .iter()
            .chain(report.transients.iter())
            .filter(|finding| holds(fill, finding))
            .count();
        report.estimated[k].held = held as i32;
        let estimate = report.estimated[k].estimate.clone();
        for finding in report
            .terminals
            .iter_mut()
            .chain(report.transients.iter_mut())
        {
            if holds(fill, finding) {
                finding.estimate = estimate.clone();
                finding.sources.clear();
            }
        }
        if fill.field == FORWARD_BIAS
            && let Some(&count) = diodes.get(&fill.figure)
            && count != 0
        {
            report.junction_diodes.push(JunctionDiodes {
                estimate: estimate.clone(),
                figure: fill.figure.clone(),
                diodes: count as i32,
                ..Default::default()
            });
        }
    }
    // The value beyond its tolerance is kept where an estimate holds the
    // finding, and of a finding over its figure over a period.
    let mut sources: Vec<String> = Vec::new();
    for finding in report
        .supplies
        .iter()
        .chain(report.terminals.iter())
        .chain(report.transients.iter())
    {
        for source in &finding.sources {
            if !sources.contains(source) {
                sources.push(source.clone());
            }
        }
    }
    report.source = sources.join("; ");
    for finding in report.supplies.iter_mut() {
        finding.beyond_v = 0.0;
    }
    for finding in report
        .terminals
        .iter_mut()
        .chain(report.transients.iter_mut())
    {
        if finding.estimate.is_empty() && !finding.over && finding.past.as_option().is_none() {
            finding.beyond_v = 0.0;
        }
    }
    Ok(())
}

/// The quantities of `device` at its terminals' voltages, `volts`, as
/// `series_quantities` gives them at a time (voltages.py's `quantities`).
pub fn quantities(device: &Device, volts: &Dict<String, f64>) -> Found<Vec<(&'static str, f64)>> {
    let series: Terminals = volts.iter().map(|(t, &v)| (t.clone(), vec![v])).collect();
    Ok(series_quantities(device, &series)?
        .into_iter()
        .map(|(q, s)| (q, s[0]))
        .collect())
}

#[cfg(test)]
#[path = "voltages_tests.rs"]
mod tests;
