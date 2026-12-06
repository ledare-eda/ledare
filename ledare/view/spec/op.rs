// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The operating point of a check's calls (bench_view.proto,
//! `OperatingPoints`): what each call's simulation kept of its operating
//! point (docs/simulations.md, "What every simulation keeps of its operating
//! point"), its capture's plot and its listing's devices, which its
//! session's result holds by the names that its stage's index gives
//! (`Outputs.capture`, `Outputs.devices`), joined to the block's schematic,
//! each distinct one once.
//!
//! A listed device is of a card, by its path in Ledare's names, and of the
//! piece of it that a PDK's cell builds; the simulation's bindings give each
//! card inside the block under test the schematic device that it is
//! (`Bindings.parts`, [`Join`]): before layout the schematic's own element,
//! after layout an extraction's card, which the block under test's places
//! and units name the schematic device of. A device inside a child block's
//! instance counts toward the instance in its noise at the block's level,
//! and is kept by its path too, `X1/MN`, the instance's name, a slash and
//! the child's device, as the nets inside an instance are, so that a child's
//! drawing shows the instance's own values. A switch of the testbench's own
//! is listed as the behavioural source that it is written as, of kind
//! `ASRC`, whose current is among the fixture's sources'
//! ([`switch_current`]).
//!
//! The page names the nets and the sources by keys of its own (js/data.mjs,
//! `netKey` and `deliveredBy`): a testbench's own net by its name in lower
//! case; a net inside the DUT's instance by `x<dut>.<net>`, and inside a
//! child's instance there by `x<dut>.<instance>/<net>`, each in lower case;
//! a voltage source by `v<name>` and a switch by `b<name>` in lower case.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use index_rust_proto::ledare::sim::Bindings;
use preparation_rust_proto::ledare::spec::Preparation;
use result_rust_proto::ledare::sim::Device;
use spec_runner::compile;
use spec_runner::results::Opened;
use spec_runner::stages::{Session, Simulated};
use waveforms_read::{Values, Waveforms};

use crate::curves::{Call, Pool, Reader};
use crate::proto;

/// What the solve's capture holds where it didn't solve.
const NO_OPERATING_POINT: &str = "no operating point";

/// Which schematic device each card that a simulation's capture lists is,
/// and the page's key of each vector of its capture, of its bindings: each
/// card by its path, the schematic device's names, the DUT's instance
/// first (`Bindings.parts`), the instance's component in the paths that of
/// a card that names the fixture's element; and of each net and voltage
/// source that its capture shows, by its label, its key on the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Join {
    /// The DUT's instance's component in its cards' paths, as the bindings
    /// give them: `DUT`, or `XDUT` where another card of the testbench
    /// claims `DUT` (sim_names' `card_components`), which no comparison
    /// with the schematic's name finds.
    inside: Option<String>,
    parts: HashMap<Vec<String>, Vec<String>>,
    nets: HashMap<String, String>,
    sources: HashMap<String, String>,
}

impl Join {
    /// The join of `bindings`, of a fixture whose block under test is its
    /// element `dut`; or why a binding doesn't make a label.
    pub fn of(bindings: &Bindings, dut: &str) -> Result<Join, String> {
        let label = |quantity: &str, path: &[String]| {
            sim_label::label(quantity, path).map_err(|error| error.to_string())
        };
        let mut found = Join::default();
        for bound in &bindings.parts {
            // The DUT's instance's component, of a card that the fixture
            // names inside its element `dut`, whatever other instance of
            // the testbench's, a driver's, sorts before it.
            if found.inside.is_none() && bound.name.first().is_some_and(|first| first == dut) {
                found.inside = bound.path.first().cloned();
            }
            found.parts.insert(bound.path.clone(), bound.name.clone());
        }
        for bound in bindings.nets.iter().chain(&bindings.part_nets) {
            if let Some(key) = net_key(&bound.name, dut) {
                found.nets.insert(label("voltage", &bound.path)?, key);
            }
        }
        for bound in &bindings.sources {
            if let [name] = bound.name.as_slice() {
                found.sources.insert(
                    label("current", &bound.path)?,
                    format!("v{}", name.to_ascii_lowercase()),
                );
            }
        }
        Ok(found)
    }

    /// The schematic device of the top schematic that the listed card
    /// `card` is, and whether it is the block's own device, not one inside
    /// a child block's instance; none of a card outside the DUT's instance,
    /// as the bindings' paths place it, `Err` of a card that no binding
    /// names.
    fn part_of(&self, card: &[String]) -> Option<Result<(&str, bool), ()>> {
        if card.first() != self.inside.as_ref() {
            return None;
        }
        match self.parts.get(card).map(Vec::as_slice) {
            Some([_, own]) => Some(Ok((own.as_str(), true))),
            Some([_, instance, _, ..]) => Some(Ok((instance.as_str(), false))),
            _ => Some(Err(())),
        }
    }

    /// The path of the device inside a child block's instance that the
    /// listed card `card` is, `X1/MN`, the instance's name, a slash, the
    /// child's device's, and deeper alike; none of a card of the block's own
    /// or of no binding.
    fn nested_of(&self, card: &[String]) -> Option<String> {
        match self.parts.get(card).map(Vec::as_slice)? {
            [_, rest @ ..] if rest.len() > 1 => Some(rest.join("/")),
            _ => None,
        }
    }
}

/// The page's key of the net of the binding's name `name`, a testbench's
/// own or one inside the DUT's instance `dut`; none of a net elsewhere.
fn net_key(name: &[String], dut: &str) -> Option<String> {
    match name {
        [net] => Some(net.to_ascii_lowercase()),
        [instance, net] if instance == dut => Some(format!(
            "x{}.{}",
            dut.to_ascii_lowercase(),
            net.to_ascii_lowercase()
        )),
        [instance, inside @ .., net] if instance == dut => Some(format!(
            "x{}.{}/{}",
            dut.to_ascii_lowercase(),
            inside
                .iter()
                .map(|found| found.to_ascii_lowercase())
                .collect::<Vec<_>>()
                .join("/"),
            net.to_ascii_lowercase()
        )),
        _ => None,
    }
}

/// The place of the net of the page's key `key` among the page's nets: the
/// key itself, but of a net inside a child's instance in the DUT's,
/// `x<dut>.<instance>/<net>`, where the instances come in its vector's name
/// as ngspice wrote it before step 6, `x<dut>.x<instance>.<net>`; so that
/// the page lists its nets in the order in which it did then, of a sorted
/// map of its vectors' names.
fn net_order(key: &str) -> String {
    match key.split_once('.') {
        Some((dut, rest)) if rest.contains('/') => {
            let mut parts: Vec<String> = rest.split('/').map(str::to_string).collect();
            let net = parts.pop().unwrap_or_default();
            let inside: Vec<String> = parts.iter().map(|part| format!("x{part}")).collect();
            format!("{dut}.{}.{net}", inside.join("."))
        }
        _ => key.to_string(),
    }
}

/// The value of a listed device's quantity `quantity`, where it has one.
fn value_of(device: &Device, quantity: &str) -> Option<f64> {
    device
        .values
        .iter()
        .find(|found| found.quantity == quantity)
        .and_then(|found| found.value)
}

/// A listed device as the page names it: its card's path and its piece.
fn listed_name(device: &Device) -> String {
    let mut path = device.card.join(".");
    if !device.piece.is_empty() {
        path.push('.');
        path.push_str(&device.piece);
    }
    path
}

/// The first value of each vector of `plot`, an operating point's, by its
/// label, the first of a label: real parts of a complex plot, which none
/// is.
fn values_by_label(plot: &Waveforms) -> Result<Vec<(String, f64)>, String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, vector) in plot.vectors().iter().enumerate() {
        if !seen.insert(vector.name.clone()) {
            continue;
        }
        let value = match plot.vector(index).map_err(|e| e.to_string())? {
            Values::Real(series) => series.to_vec(),
            Values::Complex { real, .. } => real.to_vec(),
        };
        if let Some(first) = value.first() {
            found.push((vector.name.clone(), *first));
        }
    }
    Ok(found)
}

/// A listed device's share of a noise analysis's output noise: its total,
/// and of a MOSFET's channel its thermal and its flicker noise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct DeviceNoise {
    total: f64,
    thermal: Option<f64>,
    flicker: Option<f64>,
}

/// A noise analysis's totals: its output's and its input's, and each listed
/// device's share, by its card.
#[derive(Clone, Debug, Default, PartialEq)]
struct NoiseTotals {
    output: f64,
    input: f64,
    devices: Vec<(Vec<String>, DeviceNoise)>,
}

/// The noise totals of `plot`, a noise analysis's totals' plot, of each of
/// `listed`, by the labels of their quantities (proposals/pdk_packages.md,
/// "Ledare's names"); or why the plot has no totals.
fn noise_totals(plot: &Waveforms, listed: &[Device]) -> Result<NoiseTotals, String> {
    let values: HashMap<String, f64> = values_by_label(plot)?.into_iter().collect();
    let total = |label: &str| {
        values
            .get(label)
            .copied()
            .ok_or_else(|| format!("no {label}"))
    };
    let mut found = NoiseTotals {
        output: total("output_noise_total")?,
        input: total("input_noise_total")?,
        devices: Vec::new(),
    };
    for device in listed {
        let mut path = device.card.clone();
        if !device.piece.is_empty() {
            path.push(device.piece.clone());
        }
        let of = |quantity: &str| {
            sim_label::label(quantity, &path)
                .ok()
                .and_then(|label| values.get(&label).copied())
        };
        if let Some(total) = of("noise_total") {
            found.devices.push((
                device.card.clone(),
                DeviceNoise {
                    total,
                    thermal: of("thermal_noise_total"),
                    flicker: of("flicker_noise_total"),
                },
            ));
        }
    }
    Ok(found)
}

/// The operating point that `simulated` captured, of its session
/// `session`, joined to the schematic by its bindings, `dut` the fixture's
/// element of its block under test; none where it captured none.
pub fn snapshot(simulated: &Simulated, session: &Session, dut: &str) -> Option<proto::Snapshot> {
    let outputs = simulated.located.outputs.as_option()?;
    if outputs.capture.is_empty() {
        return None;
    }
    let mut found = proto::Snapshot::default();
    let join = match Join::of(simulated.bindings, dut) {
        Ok(join) => join,
        Err(why) => {
            found.error = why;
            return Some(found);
        }
    };
    // The listing says that the capture's solve failed, whatever the plot
    // is, before the plot is opened at all.
    let Some(listing) = session.devices(&outputs.devices) else {
        found.error = format!("the result has no listing {}", outputs.devices);
        return Some(found);
    };
    if !listing.solved {
        found.error = NO_OPERATING_POINT.to_string();
        return Some(found);
    }
    let point = match session.plot(&outputs.capture) {
        Ok(Some(Opened::Plot(plot))) => values_by_label(&plot),
        Ok(Some(Opened::Empty)) => Err("its file holds no plot".to_string()),
        Ok(None) => Err("its file is missing".to_string()),
        Err(why) => Err(why.to_string()),
    };
    let point = match point {
        Ok(point) => point,
        Err(why) => {
            found.error = format!("{}: {why}", outputs.capture);
            return Some(found);
        }
    };
    // The testbench's nets and the nets inside the DUT that the capture
    // shows, and the testbench's voltage sources, each by the label that its
    // binding gives it: never a node that no binding names, as ngspice's own
    // inside a device or a switch's control's (spice_writer.rs,
    // `switch_control`), which a deck that saves no vector of its own, as
    // one whose every net is its ground, saves of all. Each in the order of
    // its key (`net_order`), as the page listed them before step 6, so that
    // a view keeps its bytes whatever order the plot holds them in.
    let mut nets: Vec<(String, &String, f64)> = Vec::new();
    let mut sources: Vec<(&String, f64)> = Vec::new();
    for (label, value) in &point {
        if let Some(key) = join.nets.get(label) {
            nets.push((net_order(key), key, *value));
        } else if let Some(key) = join.sources.get(label) {
            sources.push((key, *value));
        }
    }
    nets.sort_by(|a, b| a.0.cmp(&b.0));
    sources.sort_by(|a, b| a.0.cmp(b.0));
    for (_, key, value) in nets {
        found.nets.push(key.clone());
        found.volts.push(value);
    }
    for (key, value) in sources {
        found.sources.push(key.clone());
        found.amps.push(value);
    }
    // A switch of the testbench's own is the behavioural source that it is
    // written as, a card at the testbench's top of kind `ASRC`, whose `i` is
    // its current from `a` through it to `b`: a current of the fixture's.
    for device in &listing.devices {
        if let Some(current) = switch_current(device) {
            found
                .sources
                .push(format!("b{}", device.card[0].to_ascii_lowercase()));
            found.amps.push(current);
        }
    }
    let mut pieces: BTreeMap<String, Vec<&Device>> = BTreeMap::new();
    let mut nested: BTreeSet<&str> = BTreeSet::new();
    for device in &listing.devices {
        match join.part_of(&device.card) {
            None => {}
            Some(Err(())) => found.unjoined.push(listed_name(device)),
            Some(Ok((part, true))) => pieces.entry(part.to_string()).or_default().push(device),
            Some(Ok((part, false))) => {
                nested.insert(part);
                // Inside the instance, by its path, for the child's drawing.
                if let Some(path) = join.nested_of(&device.card) {
                    pieces.entry(path).or_default().push(device);
                }
            }
        }
    }
    for (part, listed) in &pieces {
        if !nested.contains(part.as_str()) {
            found.devices.push(device_point(part, listed));
        }
    }
    // The noise totals of its first noise analysis.
    if let Some(file) = outputs.noise_totals.iter().find(|file| !file.is_empty()) {
        let totals = match session.plot(file) {
            Ok(Some(Opened::Plot(plot))) => noise_totals(&plot, &listing.devices),
            Ok(Some(Opened::Empty)) => Err(format!("{file} holds no plot")),
            Ok(None) => Err(format!("no {file}")),
            Err(why) => Err(why.to_string()),
        };
        match totals {
            Ok(totals) => found.noise = buffa::MessageField::some(noise_shares(&totals, &join)),
            Err(why) => found.error = format!("the noise totals: {why}"),
        }
    }
    Some(found)
}

/// The current of a listed device that is a switch of the testbench's own,
/// circuit.proto's `Switch`: the behavioural source at the testbench's top,
/// of kind `ASRC`, which the netlister writes of a switch alone, its `i` its
/// current from `a` through it to `b`; none of any other device, nor of the
/// cards of the switch's control, its `VCCS` and its resistor, which are no
/// elements of the fixture's (spice_writer.rs).
pub fn switch_current(device: &Device) -> Option<f64> {
    (device.kind == "ASRC" && device.card.len() == 1 && device.piece.is_empty())
        .then(|| value_of(device, "i"))
        .flatten()
}

/// A MOSFET's `vgs` and `vds` as it conducts, of the listing's `vgs` and
/// `vds`, its netlist's gate and drain less its source (times its type): of
/// a negative `vds`, the device turned round, whose source is the netlist's
/// drain, `vgs - vds` and `-vds`, as BSIM4 solves it and gives its `vdsat`
/// and `vth` (docs/simulations.md). An extraction names each finger's
/// terminals as they lie, so that every other finger of a device whose
/// fingers share their diffusions is listed turned round.
pub fn as_conducting(vgs: f64, vds: f64) -> (f64, f64) {
    if vds < 0.0 {
        (vgs - vds, -vds)
    } else {
        (vgs, vds)
    }
}

/// A schematic device's operating point of its pieces `listed`: of a
/// MOSFET's, its current and transconductances summed, its voltages of its
/// piece of least saturation margin, each piece as it conducts
/// ([`as_conducting`]); of another's, its current where it is one card.
fn device_point(part: &str, listed: &[&Device]) -> proto::DevicePoint {
    let mosfet = listed
        .iter()
        .all(|d| d.device_class == "mosfet" && value_of(d, "vdsat").is_some());
    let mut point = proto::DevicePoint {
        part: part.to_string(),
        mosfet,
        pieces: u32::try_from(listed.len()).unwrap_or(u32::MAX),
        ..Default::default()
    };
    let get = |d: &Device, q: &str| value_of(d, q).unwrap_or(f64::NAN);
    if mosfet {
        let pieces: Vec<(f64, f64, f64, f64)> = listed
            .iter()
            .map(|d| {
                let (vgs, vds) = as_conducting(get(d, "vgs"), get(d, "vds"));
                (vgs, vds, get(d, "vdsat"), get(d, "vth"))
            })
            .collect();
        let margin = |p: &(f64, f64, f64, f64)| p.1 - p.2;
        if let Some(least) = pieces.iter().min_by(|a, b| margin(a).total_cmp(&margin(b))) {
            (point.vgs, point.vds, point.vdsat, point.vth) = *least;
        }
        point.id = listed.iter().map(|d| get(d, "id")).sum();
        point.gm = listed.iter().map(|d| get(d, "gm")).sum();
        point.gds = listed.iter().map(|d| get(d, "gds")).sum();
        point.vds_spread = pieces.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max)
            - pieces.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    } else {
        // Of one card, the current of its pieces, which a PDK's cell puts in
        // series (sky130A's resistor's two): a behavioural source's `i`, a
        // diode's `id`. Of several cards, as after layout, none: they may be
        // in series or in parallel.
        let cards: BTreeSet<&[String]> = listed.iter().map(|d| d.card.as_slice()).collect();
        let current = listed
            .iter()
            .find_map(|d| value_of(d, "i").or_else(|| value_of(d, "id")));
        match current {
            Some(current) if cards.len() == 1 => point.id = current,
            _ => point.no_current = true,
        }
    }
    point
}

/// Each schematic device's share of the noise `totals`, of its pieces, in
/// the order of the largest first; and the rest of the total.
fn noise_shares(totals: &NoiseTotals, join: &Join) -> proto::NoiseShares {
    let mut by_part: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();
    // The devices inside instances, by their paths, which the block's
    // shares count toward their instances already.
    let mut by_path: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();
    for (card, noise) in &totals.devices {
        let Some(Ok((part, _))) = join.part_of(card) else {
            continue;
        };
        let add = |entry: &mut (f64, f64, f64)| {
            entry.0 += noise.total * noise.total;
            entry.1 += noise.thermal.map_or(0.0, |v| v * v);
            entry.2 += noise.flicker.map_or(0.0, |v| v * v);
        };
        add(by_part.entry(part.to_string()).or_default());
        if let Some(path) = join.nested_of(card) {
            add(by_path.entry(path).or_default());
        }
    }
    let output = totals.output * totals.output;
    let joined: f64 = by_part.values().map(|v| v.0).sum();
    by_part.extend(by_path);
    let mut devices: Vec<proto::NoiseShare> = by_part
        .into_iter()
        .map(|(part, (power, thermal, flicker))| proto::NoiseShare {
            part,
            power,
            thermal,
            flicker,
            ..Default::default()
        })
        .collect();
    devices.sort_by(|a, b| b.power.total_cmp(&a.power).then(a.part.cmp(&b.part)));
    proto::NoiseShares {
        output,
        input_rms: totals.input,
        devices,
        rest: output - joined,
        ..Default::default()
    }
}

/// The operating points of `calls` of `pool`, those of `first` first, the
/// rest while their bytes stay within `budget`, else none of them, which
/// `note` says; `dut_of` the DUT's element of each call's fixture.
///
/// # Safety
///
/// No file under `pool`'s results' directories may be modified or truncated
/// while this runs, as it reads plots through maps of their files
/// (`spec_runner::stages`' account).
pub unsafe fn read(
    pool: &Pool,
    calls: &[Call],
    first: &BTreeSet<Call>,
    budget: usize,
    dut_of: &dyn Fn(&Call) -> Option<String>,
) -> proto::OperatingPoints {
    let mut found = proto::OperatingPoints::default();
    let plan = match build_decode::decode::<Preparation>(&pool.plan) {
        Ok(plan) => plan,
        Err(error) => {
            found.note = format!("The pool's plan doesn't decode: {error}");
            return found;
        }
    };
    let invocations: HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation> =
        plan.invocations
            .iter()
            .map(|i| (i.id.as_str(), i))
            .collect();
    // SAFETY: this function's own contract, of `pool`'s results; the reader
    // and all that is read of it are gone before it returns.
    let reader = match unsafe { Reader::new(pool) } {
        Ok(reader) => reader,
        Err(why) => {
            found.note = format!("The pool's stages don't read: {why}");
            return found;
        }
    };
    // Each call's condition as its first round's compile inputs record it, by
    // the call's id.
    let ran: HashMap<&str, String> = pool
        .compile_inputs
        .iter()
        .flat_map(|inputs| &inputs.calls)
        .filter_map(|call| {
            call.condition
                .as_option()
                .map(|c| (call.id.as_str(), recorded_name(c)))
        })
        .collect();
    // Each distinct snapshot once, by its bytes.
    let mut index: HashMap<Vec<u8>, i32> = HashMap::new();
    let mut bytes = 0usize;
    let (kept, rest): (Vec<&Call>, Vec<&Call>) = calls.iter().partition(|c| first.contains(*c));
    let mut out: Vec<proto::CallSnapshot> = Vec::new();
    let mut take = |call: &Call, found: &mut proto::OperatingPoints, bytes: &mut usize| {
        let mut entry = proto::CallSnapshot {
            test: call.test.clone(),
            condition: call.condition,
            measure: call.measure.clone(),
            snapshot: -1,
            noise: -1,
            ran: ran.get(call.id().as_str()).cloned().unwrap_or_default(),
            ..Default::default()
        };
        let Some(invocation) = invocations.get(call.id().as_str()) else {
            entry.error = "the pool's plan has no such call".to_string();
            return entry;
        };
        let dut = dut_of(call).unwrap_or_else(|| "DUT".to_string());
        let shown = match reader.shown(invocation) {
            Ok(shown) => shown,
            Err(why) => {
                entry.error = why;
                return entry;
            }
        };
        for simulated in &shown {
            let snap = match reader.session(simulated) {
                Ok(session) => snapshot(simulated, &session, &dut),
                Err(why) => {
                    entry.error = why;
                    continue;
                }
            };
            let Some(snap) = snap else { continue };
            let has_noise = snap.noise.as_option().is_some();
            let key = buffa::Message::encode_to_vec(&snap);
            let at = match index.get(&key) {
                Some(&at) => at,
                None => {
                    let at = i32::try_from(found.snapshots.len()).unwrap_or(i32::MAX);
                    *bytes += size(&snap);
                    index.insert(key, at);
                    found.snapshots.push(snap);
                    at
                }
            };
            if entry.snapshot < 0 {
                entry.snapshot = at;
            }
            if has_noise && entry.noise < 0 {
                entry.noise = at;
            }
        }
        if entry.snapshot < 0 && entry.error.is_empty() {
            entry.error = "its simulations kept no operating point".to_string();
        }
        entry
    };
    for call in crate::curves::ordered(kept, &invocations, &reader) {
        out.push(take(call, &mut found, &mut bytes));
    }
    let before = (out.len(), found.snapshots.len());
    let mut over = false;
    for call in crate::curves::ordered(rest, &invocations, &reader) {
        out.push(take(call, &mut found, &mut bytes));
        if bytes > budget {
            over = true;
            break;
        }
    }
    if over {
        out.truncate(before.0);
        found.snapshots.truncate(before.1);
        found.note = "Operating points are kept for the conditions that keep their curves only; all of them would pass the page's budget.".to_string();
    }
    out.sort_by(|a, b| (&a.test, a.condition, &a.measure).cmp(&(&b.test, b.condition, &b.measure)));
    found.calls = out;
    found
}

/// A condition as a call's request records it, named as a test's condition
/// is (`summary::short_condition`): the typical passive corner unsaid.
fn recorded_name(condition: &compile::Condition) -> String {
    let passive = &condition.passive_corner;
    crate::summary::short_condition(&proto::Condition {
        corner: condition.corner.clone(),
        passive_corner: if passive == spec_runner::conditions::TYPICAL_PASSIVE_CORNER {
            String::new()
        } else {
            passive.clone()
        },
        temperature_c: condition
            .temperature
            .as_option()
            .and_then(|q| q.value)
            .unwrap_or(f64::NAN),
        supply_scale: condition
            .supply_scale
            .as_option()
            .and_then(|q| q.value)
            .unwrap_or(f64::NAN),
        swept: condition
            .swept
            .iter()
            .map(|s| {
                let quantity = s.quantity.as_option();
                proto::Swept {
                    name: s.name.clone(),
                    value: buffa::MessageField::some(crate::fill::figure(
                        &quantity::evaluator::Value::new(
                            quantity.and_then(|q| q.value).unwrap_or(f64::NAN),
                            quantity.and_then(|q| q.unit.as_deref()).unwrap_or(""),
                        ),
                    )),
                    ..Default::default()
                }
            })
            .collect(),
        ..Default::default()
    })
}

/// How many devices the summary names of a line's worst condition.
const SUMMARY_DEVICES: usize = 3;

/// The summary's line of `line`'s operating point at its worst condition,
/// in `view`'s check `results`, "at <condition>, of the call of <measure>,
/// one of <N> calls: ...": the condition that the call ran at, in full, as
/// its record holds it (`CallSnapshot.ran`), else the line's; how many of
/// the line's calls ran there, where more than one did; and of
/// the line's measures' calls there, the first whose snapshot is a solve's
/// or that kept noise totals, else the first that kept a snapshot; of a
/// call that kept noise totals, the devices of the largest shares of its
/// output noise power, else the MOSFETs closest to leaving saturation,
/// each with its margin; none where no call kept an operating point.
pub fn summary_line(
    view: &proto::BenchView,
    results: &proto::Results,
    line: &proto::Line,
) -> Option<String> {
    let points = results.operating_points.as_option()?;
    let cell = line.cells.get(usize::try_from(line.worst).ok()?)?;
    let test = view.tests.iter().find(|t| t.name == line.test)?;
    let expectation = crate::results::line_expectation(test, line)?;
    let at = |index: i32| {
        usize::try_from(index)
            .ok()
            .and_then(|i| points.snapshots.get(i))
    };
    let calls: Vec<&proto::CallSnapshot> = expectation
        .measures
        .iter()
        .filter_map(|measure| {
            points.calls.iter().find(|c| {
                c.test == line.test
                    && c.condition == cell.condition
                    && &c.measure == measure
                    && c.snapshot >= 0
            })
        })
        .collect();
    let usable = |c: &&&proto::CallSnapshot| {
        at(c.noise).is_some_and(|s| s.noise.as_option().is_some())
            || at(c.snapshot).is_some_and(|s| s.error.is_empty())
    };
    let call = *calls.iter().find(usable).or(calls.first())?;
    let said = summary_of(call, &at)?;
    let ran = if call.ran.is_empty() {
        crate::summary::conditions_of(view, &line.test)
            .get(cell.condition as usize)
            .map(crate::summary::short_condition)
            .unwrap_or_default()
    } else {
        call.ran.clone()
    };
    let of = points
        .calls
        .iter()
        .filter(|c| {
            c.test == line.test
                && c.condition == cell.condition
                && expectation.measures.contains(&c.measure)
        })
        .count();
    let others = if of > 1 {
        format!(", one of {of} calls")
    } else {
        String::new()
    };
    Some(format!(
        "at {ran}, of the call of {}{others}: {said}",
        call.measure
    ))
}

/// What the summary says of `call`'s operating point (`summary_line`), its
/// snapshots by `at`.
fn summary_of<'s>(
    call: &proto::CallSnapshot,
    at: &dyn Fn(i32) -> Option<&'s proto::Snapshot>,
) -> Option<String> {
    if let Some(noise) = at(call.noise).and_then(|s| s.noise.as_option()) {
        // The block's own devices, not those inside its instances, which
        // its instances' shares count already.
        let named: Vec<String> = noise
            .devices
            .iter()
            .filter(|d| !d.part.contains('/'))
            .take(SUMMARY_DEVICES)
            .map(|d| format!("{} {:.1}%", d.part, 100.0 * d.power / noise.output))
            .collect();
        return Some(format!("largest noise shares {}", named.join(", ")));
    }
    let snap = at(call.snapshot)?;
    if !snap.error.is_empty() {
        return Some(snap.error.clone());
    }
    let mut mosfets: Vec<&proto::DevicePoint> = snap
        .devices
        .iter()
        .filter(|d| d.mosfet && !d.part.contains('/'))
        .collect();
    mosfets.sort_by(|a, b| (a.vds - a.vdsat).total_cmp(&(b.vds - b.vdsat)));
    if mosfets.is_empty() {
        return None;
    }
    let named: Vec<String> = mosfets
        .iter()
        .take(SUMMARY_DEVICES)
        .map(|d| {
            // In words where it is past saturation, as its sign alone was
            // misread; signed where it is in saturation.
            let margin = 1e3 * (d.vds - d.vdsat);
            if margin < 0.0 {
                format!(
                    "{} {} mV past saturation",
                    d.part,
                    crate::fill::significant(-margin)
                )
            } else {
                format!("{} +{} mV", d.part, crate::fill::significant(margin))
            }
        })
        .collect();
    Some(format!(
        "closest to leaving saturation {}",
        named.join(", ")
    ))
}

/// About the bytes that a snapshot takes in a page's data (`json`): its
/// numbers at the page's precision, its names being the check's, once.
pub fn size(snap: &proto::Snapshot) -> usize {
    let values = snap.nets.len() + snap.sources.len() + snap.devices.len() * 9;
    let noise = snap
        .noise
        .as_option()
        .map_or(0, |n| 30 + n.devices.len() * 30);
    values * 9 + noise + 24
}

/// A number as the page's data writes an operating point's: five
/// significant digits, the shorter of its plain and its exponent forms,
/// null of what isn't finite.
fn short(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_string();
    }
    let exponent = format!("{value:.4e}");
    let rounded: f64 = exponent.parse().unwrap_or(value);
    let plain = format!("{rounded}");
    let mantissa = exponent
        .split_once('e')
        .map_or(exponent.as_str(), |(m, _)| m);
    let trimmed = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    let compact = match exponent.split_once('e') {
        Some((_, "0")) | None => trimmed.to_string(),
        Some((_, power)) => format!("{trimmed}e{power}"),
    };
    if compact.len() < plain.len() {
        compact
    } else {
        plain
    }
}

/// A check's operating points as the page's data holds them, of names that
/// its snapshots share once: `"op":{"k":[<net>...],"q":[<source>...],
/// "p":[<part>...],"u":[<unjoined>...],"s":[<snapshot>...],
/// "c":{<test>/<index>/<measure>:[<snapshot>,<noise>,<error>]},"note":...}`;
/// a snapshot `{"e":<error>}` or `{"n":[<V> of each net],"i":[<A> of each
/// source],"d":[of each part, null or [<mosfet 0|1>,<pieces>,<id>,<vgs>,
/// <vds>,<vdsat>,<vth>,<gm>,<gds>,<vds spread>]],"z":[<output V²>,<input
/// rms>,[[<part's index>,<V²>,<thermal>,<flicker>]...],<rest V²>]}`, a value
/// that a snapshot lacks null, and a device without its current null of it.
pub fn json(points: &proto::OperatingPoints, out: &mut String) {
    let js = crate::html::json_string;
    let mut nets: Vec<&str> = Vec::new();
    let mut sources: Vec<&str> = Vec::new();
    let mut parts: Vec<&str> = Vec::new();
    let mut unjoined: Vec<&str> = Vec::new();
    fn add<'n>(list: &mut Vec<&'n str>, name: &'n str) {
        if !list.contains(&name) {
            list.push(name);
        }
    }
    for snap in &points.snapshots {
        snap.nets.iter().for_each(|n| add(&mut nets, n.as_str()));
        snap.sources
            .iter()
            .for_each(|n| add(&mut sources, n.as_str()));
        snap.devices
            .iter()
            .for_each(|d| add(&mut parts, d.part.as_str()));
        if let Some(noise) = snap.noise.as_option() {
            noise
                .devices
                .iter()
                .for_each(|d| add(&mut parts, d.part.as_str()));
        }
        snap.unjoined
            .iter()
            .for_each(|n| add(&mut unjoined, n.as_str()));
    }
    let names = |list: &[&str]| list.iter().map(|n| js(n)).collect::<Vec<_>>().join(",");
    out.push_str(&format!(
        ",\"op\":{{\"k\":[{}],\"q\":[{}],\"p\":[{}],\"u\":[{}],\"s\":[",
        names(&nets),
        names(&sources),
        names(&parts),
        names(&unjoined)
    ));
    for (i, snap) in points.snapshots.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if !snap.error.is_empty() && snap.nets.is_empty() {
            out.push_str(&format!("{{\"e\":{}}}", js(&snap.error)));
            continue;
        }
        let aligned = |keys: &[&str], names: &[String], values: &[f64]| -> String {
            keys.iter()
                .map(|k| {
                    names
                        .iter()
                        .position(|n| n == k)
                        .map_or("null".to_string(), |at| short(values[at]))
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let devices: Vec<String> = parts
            .iter()
            .map(|part| match snap.devices.iter().find(|d| d.part == *part) {
                None => "null".to_string(),
                Some(d) => {
                    let id = if d.no_current {
                        "null".to_string()
                    } else {
                        short(d.id)
                    };
                    let mut fields = vec![u8::from(d.mosfet).to_string(), d.pieces.to_string(), id];
                    if d.mosfet {
                        fields.extend(
                            [d.vgs, d.vds, d.vdsat, d.vth, d.gm, d.gds, d.vds_spread]
                                .iter()
                                .map(|v| short(*v)),
                        );
                    }
                    format!("[{}]", fields.join(","))
                }
            })
            .collect();
        out.push_str(&format!(
            "{{\"n\":[{}],\"i\":[{}],\"d\":[{}]",
            aligned(&nets, &snap.nets, &snap.volts),
            aligned(&sources, &snap.sources, &snap.amps),
            devices.join(",")
        ));
        if let Some(noise) = snap.noise.as_option() {
            let shares: Vec<String> = noise
                .devices
                .iter()
                .map(|d| {
                    format!(
                        "[{},{},{},{}]",
                        parts.iter().position(|p| *p == d.part).unwrap_or(0),
                        short(d.power),
                        short(d.thermal),
                        short(d.flicker)
                    )
                })
                .collect();
            out.push_str(&format!(
                ",\"z\":[{},{},[{}],{}]",
                short(noise.output),
                short(noise.input_rms),
                shares.join(","),
                short(noise.rest)
            ));
        }
        if !snap.error.is_empty() {
            out.push_str(&format!(",\"e\":{}", js(&snap.error)));
        }
        out.push('}');
    }
    out.push_str("],\"c\":{");
    for (i, call) in points.calls.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{}:[{},{},{},{}]",
            js(&format!(
                "{}/{}/{}",
                call.test, call.condition, call.measure
            )),
            call.snapshot,
            call.noise,
            js(&call.error),
            js(&crate::display::text(&call.ran))
        ));
    }
    out.push_str(&format!("}},\"note\":{}}}", js(&points.note)));
}

// Left out of the build until step 6's readers read each stage's index, which rewrites it.
#[cfg(any())]
#[path = "op_tests.rs"]
mod tests;
