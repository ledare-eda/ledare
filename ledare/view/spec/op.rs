// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The operating point of a check's calls (bench_view.proto,
//! `OperatingPoints`): what each call's simulation kept of its operating
//! point (docs/simulations.md, "What every simulation keeps of its operating
//! point"), read of its session's files by the crate `op_point`, joined to
//! the block's schematic, each distinct one once.
//!
//! A listed device inside the block under test is named
//! `<letter>.<dut>.<card>[.<inside>]...`, `<dut>` the instance of the
//! fixture's DUT, `xdut`. Its card is a schematic device's ([`Join`]):
//! before layout the card of the schematic's own element, `xm6` of an
//! instance of a PDK cell or a child block and `r1` of a primitive; after
//! layout an extraction's card, `x7`, which the block under test's places
//! and units name the schematic device of. One level inside the card is the
//! device that a PDK cell builds (the PDK's cell-devices file),
//! `msky130_fd_pr__nfet_01v8`; deeper ones are inside a child block, whose
//! devices count toward the child's instance in its noise at the block's
//! level, and are kept by their path too, `X1/MN`, the instance's name, a
//! slash and the child's device, as the nets inside an instance are,
//! `xdut.x1/y` (where the netlist names them, before layout), so that a
//! child's drawing shows the instance's own values. A switch of the
//! testbench's own is listed as the behavioural source that it is written
//! as, `b<name>`, whose current is among the fixture's sources'
//! ([`switch_current`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use op_point::{Captured, Device, NoiseTotals};
use preparation_rust_proto::ledare::spec::{Preparation, PreparedSession};
use spec_runner::compile;
use spec_runner::results::{Opened, SessionFiles};

use crate::curves::{Call, Pool, Reader};
use crate::proto;

/// Which schematic device each card inside the block under test is, by the
/// card's name in lower case; and, before layout, the block's own nets in
/// lower case, of which the snapshot keeps the voltages inside the DUT.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Join {
    cards: BTreeMap<String, String>,
    nets: BTreeSet<String>,
    /// Before layout, the block's own module and each module's cards, by
    /// the module's name, through which a name inside an instance is the
    /// instance's device or net.
    inside: Option<(String, BTreeMap<String, ModuleCards>)>,
    /// After layout, whether its places name the devices inside an
    /// instance by their paths, `X1.M3`.
    nested_places: bool,
}

/// A module's cards: each instance's, `x<instance>` in lower case, its
/// instance's name and module; each device's, its device's name; and its
/// nets in lower case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModuleCards {
    pub instances: BTreeMap<String, (String, String)>,
    pub devices: BTreeMap<String, String>,
    pub nets: BTreeSet<String>,
}

impl Join {
    /// Before layout, of the schematic's devices and instances, each
    /// `(card, part)`, its card as the netlister names it (fill.rs, `card`),
    /// and of the block's nets `nets`, each as the circuit names it, dots
    /// and all ("M1.d").
    pub fn schematic<'p>(
        cards: impl IntoIterator<Item = (&'p str, &'p str)>,
        nets: impl IntoIterator<Item = &'p str>,
    ) -> Join {
        Join {
            cards: cards
                .into_iter()
                .map(|(card, part)| (card.to_ascii_lowercase(), part.to_string()))
                .collect(),
            nets: nets.into_iter().map(str::to_ascii_lowercase).collect(),
            inside: None,
            nested_places: false,
        }
    }

    /// The join, which also knows each module's cards, `modules`, by its
    /// name, the block's own `top`: of the names inside an instance, before
    /// layout.
    #[must_use]
    pub fn with_modules(mut self, top: &str, modules: BTreeMap<String, ModuleCards>) -> Join {
        self.inside = Some((top.to_string(), modules));
        self
    }

    /// After layout, of the block under test's fixture: each card that its
    /// places (of MOSFETs) and its units (of the devices of cells that vary)
    /// give a schematic device of, in every module that it annotates.
    pub fn extracted(dut: &compile::Fixture) -> Join {
        let mut cards = BTreeMap::new();
        for annotated in &dut.annotated {
            if let Some(places) = annotated.places.as_option() {
                for place in places.places.iter().filter(|p| !p.instance.is_empty()) {
                    cards.insert(place.instance.to_ascii_lowercase(), place.device.clone());
                }
            }
            if let Some(units) = annotated.units.as_option() {
                for unit in units.units.iter().filter(|u| !u.instance.is_empty()) {
                    cards
                        .entry(unit.instance.to_ascii_lowercase())
                        .or_insert_with(|| unit.device.clone());
                }
            }
        }
        Join {
            cards,
            nets: BTreeSet::new(),
            inside: None,
            nested_places: true,
        }
    }

    /// The path of the device inside a child block's instance that the
    /// listed device `name` is a piece of, `X1/MN`, the instance's name,
    /// a slash, the child's device's, and deeper alike; none of a device of
    /// the block's own, outside `dut` or of no known card.
    fn nested_of(&self, name: &str, dut: &str) -> Option<String> {
        let mut words = name.split('.');
        let _letter = words.next()?;
        if words.next()? != dut {
            return None;
        }
        let rest: Vec<&str> = words.collect();
        // After layout, the places name the devices inside an instance;
        // before it, the cards of each module do.
        if let (false, Some((top, modules))) = (self.nested_places, &self.inside) {
            let mut module = modules.get(top)?;
            let mut path: Vec<&str> = Vec::new();
            let mut at = 0;
            while let Some((instance, child)) = rest.get(at).and_then(|w| module.instances.get(*w))
            {
                path.push(instance);
                module = modules.get(child)?;
                at += 1;
            }
            let device = module.devices.get(*rest.get(at)?)?;
            // The device that its card's cell builds, not one deeper.
            if path.is_empty() || rest.len() - at - 1 > 1 {
                return None;
            }
            return Some(format!("{}/{device}", path.join("/")));
        }
        if !self.nested_places {
            return None;
        }
        let device = self.cards.get(*rest.first()?)?;
        (device.contains('.') && rest.len() <= 2).then(|| device.replace('.', "/"))
    }

    /// The key of a net inside a child block's instance, `<dut>.x1/y`,
    /// of its name in the snapshot below the DUT's instance, `xx1.y`:
    /// before layout the netlist's path of instances, after it the node by
    /// which the extraction names the child's net, the same words, which
    /// the capture keeps of the schematic's nets (ledare/sim/capture_test.py,
    /// "an extracted module keeps its schematic's nets"); none of the
    /// block's own nets, of a piece of wire between them (`xx1.mid.n0`), or
    /// of no module's cards given (`with_modules`).
    fn nested_net(&self, rest: &str, dut: &str) -> Option<String> {
        let (top, modules) = self.inside.as_ref()?;
        let mut module = modules.get(top)?;
        let mut path: Vec<String> = Vec::new();
        let mut words = rest.split('.').peekable();
        while let Some((instance, child)) = words.peek().and_then(|w| module.instances.get(*w)) {
            path.push(instance.to_ascii_lowercase());
            module = modules.get(child)?;
            words.next();
        }
        let net = words.collect::<Vec<_>>().join(".");
        (!path.is_empty() && module.nets.contains(&net))
            .then(|| format!("{dut}.{}/{net}", path.join("/")))
    }

    /// The schematic device of the top schematic that the listed device
    /// `name` is a piece of, and whether it is the device that its card's
    /// cell builds, not one inside a child block; none of a device outside
    /// `dut`, the DUT's instance in lower case, or of a card that no device
    /// is known of, `Err` with its card.
    fn part_of<'j>(&'j self, name: &str, dut: &str) -> Option<Result<(&'j str, bool), ()>> {
        let mut words = name.split('.');
        let _letter = words.next()?;
        if words.next()? != dut {
            return None;
        }
        let card = words.next()?;
        let inside = words.count();
        match self.cards.get(card) {
            // After layout of a hierarchical block, a device of a child is
            // named by its path from the top, `X1.M3`, as places name it.
            Some(device) => {
                let (top, nested) = match device.split_once('.') {
                    Some((top, _)) => (top, true),
                    None => (device.as_str(), false),
                };
                Some(Ok((top, inside <= 1 && !nested)))
            }
            None => Some(Err(())),
        }
    }
}

/// The DUT's instance as ngspice names it, of the fixture's element `dut`.
pub fn dut_instance(dut: &str) -> String {
    format!("x{}", dut.to_ascii_lowercase())
}

/// The operating point of a session's files `files` at `seed`, joined to
/// the schematic by `join`, `dut` the DUT's instance; none where the
/// session kept none, as a session of before the capture.
pub fn snapshot(
    files: &SessionFiles,
    seed: u32,
    dut: &str,
    join: &Join,
) -> Option<proto::Snapshot> {
    let name = format!("{seed}_op.raw");
    let mut found = proto::Snapshot::default();
    // None where the session kept no operating point, as a session of
    // before the capture.
    match files.plot_path(&name) {
        Ok(None) => return None,
        Ok(Some(_)) => {}
        Err(why) => {
            found.error = format!("{name}: {why}");
            return Some(found);
        }
    }
    // The listing's mark that the capture's solve failed, which holds
    // whatever the plot is, before the plot is opened at all.
    let listing = files
        .text(&format!("{seed}_devices.show"))
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default();
    let devices = op_point::devices(&listing);
    if let Ok(Captured::NoOperatingPoint) = devices {
        found.error = op_point::NO_OPERATING_POINT.replace('_', " ");
        return Some(found);
    }
    let point = match files.plot(&name) {
        Ok(None) => return None,
        Ok(Some(Opened::Plot(plot))) => op_point::op_plot(Some(&plot)),
        Ok(Some(Opened::Empty)) => op_point::op_plot(None),
        Err(why) => Err(op_point::OpError(why.to_string())),
    };
    let (point, devices) = match (point, devices) {
        (Ok(Captured::Values(point)), Ok(Captured::Values(devices))) => (point, devices),
        (Ok(Captured::NoOperatingPoint), _) | (_, Ok(Captured::NoOperatingPoint)) => {
            found.error = op_point::NO_OPERATING_POINT.replace('_', " ");
            return Some(found);
        }
        (Err(why), _) => {
            found.error = format!("{seed}_op.raw: {why}");
            return Some(found);
        }
        (_, Err(why)) => {
            found.error = format!("{seed}_devices.show: {why}");
            return Some(found);
        }
    };
    // The testbench's nets and the nets inside the DUT, not those deeper:
    // before layout the block's own by their names, which may hold dots;
    // after it, which knows no names of the extraction's, those of no dot.
    // Never a name with a `#`, which no net or device of a circuit holds:
    // ngspice's own nodes inside a device, and a switch's control's node
    // (spice_writer.rs, `switch_control`), which a deck that saves no vector
    // of its own, as one whose every net is its ground, saves of all.
    // Nor ngspice's `v(all)` beside a plot's one vector: its `write <file>
    // all` of a plot of one vector writes that vector again, as the value of
    // `all`, which a deck that saves one vector alone, as one whose every pin
    // is its ground but a switch's control's node, holds.
    let twin = point.len() == 2
        && point
            .get("v(all)")
            .is_some_and(|all| point.iter().any(|(n, v)| n != "v(all)" && v == all));
    let inner = format!("{dut}.");
    for (name, value) in point
        .iter()
        .filter(|(name, _)| !name.contains('#') && !(twin && name.as_str() == "v(all)"))
    {
        if let Some(net) = name.strip_prefix("v(").and_then(|n| n.strip_suffix(')')) {
            let kept = match net.strip_prefix(&inner) {
                Some(rest) if !join.nets.is_empty() => join.nets.contains(rest),
                Some(rest) => !rest.contains('.'),
                None => !net.contains('.'),
            };
            if kept {
                found.nets.push(net.to_string());
                found.volts.push(*value);
            } else if let Some(key) = net
                .strip_prefix(&inner)
                .and_then(|rest| join.nested_net(rest, dut))
            {
                found.nets.push(key);
                found.volts.push(*value);
            }
        } else if let Some(source) = name.strip_prefix("i(").and_then(|n| n.strip_suffix(')')) {
            found.sources.push(source.to_string());
            found.amps.push(*value);
        }
    }
    // A switch of the testbench's own is the behavioural source that the
    // netlister writes it as, the one card at the testbench's top that the
    // listing lists as one, `ASRC`, of no instance's path: `b<name>`, whose
    // `i` is its current from `a` through it to `b`, as a voltage source's
    // `i(v<name>)` is from `p` through it to `n`. So it is a current of the
    // fixture's, by its name in the listing.
    for device in &devices {
        if let Some(current) = switch_current(device) {
            found.sources.push(device.name.clone());
            found.amps.push(current);
        }
    }
    let mut pieces: BTreeMap<String, Vec<&Device>> = BTreeMap::new();
    let mut nested: BTreeSet<&str> = BTreeSet::new();
    for device in &devices {
        match join.part_of(&device.name, dut) {
            None => {}
            Some(Err(())) => found.unjoined.push(device.name.clone()),
            Some(Ok((part, true))) => pieces.entry(part.to_string()).or_default().push(device),
            Some(Ok((part, false))) => {
                nested.insert(part);
                // Inside the instance, by its path, for the child's drawing.
                if let Some(path) = join.nested_of(&device.name, dut) {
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
    let noise_name = format!("{seed}_0_noise.raw");
    let names = match files.names() {
        Ok(names) => names,
        Err(why) => {
            found.error = format!("the noise totals: {why}");
            return Some(found);
        }
    };
    let noise = names
        .iter()
        .filter(|name| name.starts_with(&format!("{seed}_")) && name.ends_with("_noise.raw"))
        .min_by_key(|name| (name.as_str() != noise_name, name.len(), name.as_str()));
    if let Some(name) = noise {
        let totals = match files.plot(name) {
            Ok(Some(Opened::Plot(plot))) => {
                op_point::noise_totals(Some(&plot)).map_err(|why| why.0)
            }
            Ok(Some(Opened::Empty)) => op_point::noise_totals(None).map_err(|why| why.0),
            Ok(None) => Err(format!("no {name}")),
            Err(why) => Err(why.to_string()),
        };
        match totals {
            Ok(totals) => found.noise = buffa::MessageField::some(noise_shares(&totals, dut, join)),
            Err(why) => found.error = format!("the noise totals: {why}"),
        }
    }
    Some(found)
}

/// The current of a listed device that is a switch of the testbench's own,
/// circuit.proto's `Switch` `<name>`: the behavioural source `b<name>` at
/// the testbench's top, of kind `ASRC`, which the netlister writes of a
/// switch alone (ledare/toolbox/ngspice/compile/spice_writer.rs), its `i`
/// its current from `a` through it to `b`; none of any other device, nor
/// of the switch's control's source, the `VCCS` `g<name>#control`, which is
/// no element of the fixture's.
pub fn switch_current(device: &Device) -> Option<f64> {
    (device.kind == "ASRC" && device.name.starts_with('b') && !device.name.contains('.'))
        .then(|| device.get("i"))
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
/// ([`as_conducting`]); of another's, its current where it is one piece.
fn device_point(part: &str, listed: &[&Device]) -> proto::DevicePoint {
    let mosfet = listed
        .iter()
        .all(|d| d.name.starts_with("m.") && d.get("vdsat").is_some());
    let mut point = proto::DevicePoint {
        part: part.to_string(),
        mosfet,
        pieces: u32::try_from(listed.len()).unwrap_or(u32::MAX),
        ..Default::default()
    };
    let get = |d: &Device, q: &str| d.get(q).unwrap_or(f64::NAN);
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
        // series (sky130A's resistor's `brend` and `brhrpoly_0p35`): a
        // behavioural source's `i`, a diode's `id`. Of several cards, as
        // after layout, none: they may be in series or in parallel.
        let cards: BTreeSet<Option<&str>> =
            listed.iter().map(|d| d.name.split('.').nth(2)).collect();
        let current = listed
            .iter()
            .find_map(|d| d.get("i").or_else(|| d.get("id")));
        match current {
            Some(current) if cards.len() == 1 => point.id = current,
            _ => point.no_current = true,
        }
    }
    point
}

/// Each schematic device's share of the noise `totals`, of its pieces, in
/// the order of the largest first; and the rest of the total.
fn noise_shares(totals: &NoiseTotals, dut: &str, join: &Join) -> proto::NoiseShares {
    let mut by_part: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();
    // The devices inside instances, by their paths, which the block's
    // shares count toward their instances already.
    let mut by_path: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();
    for (name, noise) in &totals.devices {
        let Some(Ok((part, _))) = join.part_of(name, dut) else {
            continue;
        };
        let add = |entry: &mut (f64, f64, f64)| {
            entry.0 += noise.total * noise.total;
            entry.1 += noise.thermal.map_or(0.0, |v| v * v);
            entry.2 += noise.flicker.map_or(0.0, |v| v * v);
        };
        add(by_part.entry(part.to_string()).or_default());
        if let Some(path) = join.nested_of(name, dut) {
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

/// What the view reads of a check beside its pool: the block's schematic
/// devices before layout, or the block under test's fixture after it.
pub enum Devices<'a> {
    /// Each device's and instance's `(card, part)`, and the block's nets.
    Schematic {
        cards: Vec<(String, String)>,
        nets: Vec<String>,
        /// The block's own module's name and each module's cards.
        modules: (String, BTreeMap<String, ModuleCards>),
    },
    /// The block under test's fixture, and as before layout the block's own
    /// module's name and each module's cards, by which the nets inside its
    /// instances are named.
    Extracted {
        dut: &'a compile::Fixture,
        modules: (String, BTreeMap<String, ModuleCards>),
    },
}

/// The operating points of `calls` of `pool`, those of `first` first, the
/// rest while their bytes stay within `budget`, else none of them, which
/// `note` says; `dut_of` the DUT's element of each call's fixture.
///
/// # Safety
///
/// No file under `pool`'s results' directories may be modified or truncated
/// while this runs, as it reads plots through maps of their files
/// (`spec_runner::results`'s account).
pub unsafe fn read(
    pool: &Pool,
    calls: &[Call],
    first: &BTreeSet<Call>,
    budget: usize,
    devices: &Devices,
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
    let join = match devices {
        Devices::Schematic {
            cards,
            nets,
            modules,
        } => Join::schematic(
            cards
                .iter()
                .map(|(card, part)| (card.as_str(), part.as_str())),
            nets.iter().map(String::as_str),
        )
        .with_modules(&modules.0, modules.1.clone()),
        Devices::Extracted { dut, modules } => {
            Join::extracted(dut).with_modules(&modules.0, modules.1.clone())
        }
    };
    let invocations: HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation> =
        plan.invocations
            .iter()
            .map(|i| (i.id.as_str(), i))
            .collect();
    // SAFETY: this function's own contract, of `pool`'s results; the reader
    // and all that is read of it are gone before it returns.
    let mut reader = unsafe { Reader::new(&plan, &pool.results) };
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
    let mut take = |call: &Call,
                    reader: &mut Reader,
                    found: &mut proto::OperatingPoints,
                    bytes: &mut usize| {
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
        let dut = dut_instance(&dut_of(call).unwrap_or_else(|| "DUT".to_string()));
        for session in invocation.sessions.iter().filter(|s| !s.mismatch_models) {
            let snap = match reader.result(session) {
                Ok(result) => session_snapshot(session, &result, &dut, &join),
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
    for call in crate::curves::ordered(kept, &invocations, &plan) {
        out.push(take(call, &mut reader, &mut found, &mut bytes));
    }
    let before = (out.len(), found.snapshots.len());
    let mut over = false;
    for call in crate::curves::ordered(rest, &invocations, &plan) {
        out.push(take(call, &mut reader, &mut found, &mut bytes));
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

/// A session's operating point, of its seed's outputs.
fn session_snapshot(
    session: &PreparedSession,
    files: &SessionFiles,
    dut: &str,
    join: &Join,
) -> Option<proto::Snapshot> {
    snapshot(files, session.seed, dut, join)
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

#[cfg(test)]
#[path = "op_tests.rs"]
mod tests;
