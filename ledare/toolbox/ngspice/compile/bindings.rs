// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Resolving per-simulation [`Bindings`] (`probes`, `nets`, `sources`, `kept`,
//! `parts`, and `part_nets`) and `Kept` device quantities from a simulation's
//! own fixture and its lowered [`DeckModel`] (`proposals/done/pdk_packages.md`,
//! "The index" and "Ledare's names").

use std::collections::{HashMap, HashSet};

use buffa::MessageField;
use circuit_rust_proto::ledare::{Module, Netlist, Package, Polarity, device, module, port};
use compile_rust_proto::ledare::sim as compile;
use index_rust_proto::ledare::sim::{Bindings, Bound, Break, Meter, Reading, Vectors, Weighted};
use kept_rust_proto::ledare::sim::Kept;
use ledare_literals::quoted;
use sim_compile::adapt::{ExtractedFixture, Probe, Simulation};
use sim_compile::gradient::{
    Gradient, Parameter as GradientParameter, Polarity as GradientPolarity,
};
use sim_compile::meters::Meters;
use sim_compile::process::Process;
use sim_compile::spice_writer;
use sim_names::{Kind, cell_device_paths, probed, quantities};
use vector_rust_proto::ledare::sim::Vector;

use crate::deck_tables::{DeckCard, DeckModel, DeckScope, pdk_cell_classes};

/// The quantities of devices that `sim` keeps (`Simulation.kept`), in
/// order.
///
/// # Errors
///
/// Returns an error if `sim` carries a field that `ledare.sim.Simulation`
/// doesn't have, as one of a later format would be dropped without a word,
/// such as the reserved `device_currents`.
pub fn decode_kept(sim: &compile::Simulation) -> Result<Vec<Kept>, String> {
    if let Some(field) = sim.__buffa_unknown_fields.iter().next() {
        return Err(format!(
            "Simulation carries unexpected unknown field {}",
            field.number
        ));
    }
    Ok(sim.kept.clone())
}

/// Validates every [`Kept`] entry against `fixture` before deck lowering:
/// checks quantity (`"channel_current"`), exact instance/device walk, and
/// that every target device is a MOSFET.
///
/// Running this before `compile_simulation` guarantees that an invalid or
/// non-MOSFET `Kept` is refused with its own message even when the analyses
/// would otherwise share a session.
pub fn validate_kept(
    fixture: &ExtractedFixture,
    kept: &[Kept],
    pdk: &Process,
) -> Result<(), String> {
    if kept.is_empty() {
        return Ok(());
    }
    let modules: HashMap<&str, &Module> = fixture
        .testbench
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let top = *modules.get(fixture.testbench.top.as_str()).ok_or_else(|| {
        format!(
            "the testbench has no module {}",
            quoted(&fixture.testbench.top)
        )
    })?;
    let cell_classes = pdk_cell_classes(&pdk.descriptor);
    for item in kept {
        if item.quantity != quantities::CHANNEL_CURRENT {
            return Err(format!(
                "unsupported kept quantity {}; only {} is supported",
                quoted(&item.quantity),
                quoted(quantities::CHANNEL_CURRENT)
            ));
        }
        let Some((leaf_name, instances)) = item.device.split_last() else {
            return Err("kept entry has an empty device path".to_string());
        };
        let mut module = top;
        for inst_name in instances {
            let Some(module::Body::Netlist(netlist)) = &module.body else {
                return Err(format!(
                    "kept device {}: {} has no instance {}",
                    item.device.join("."),
                    module.name,
                    quoted(inst_name)
                ));
            };
            let Some(inst) = netlist.instances.iter().find(|i| i.name == *inst_name) else {
                return Err(format!(
                    "kept device {}: {} has no instance {}",
                    item.device.join("."),
                    module.name,
                    quoted(inst_name)
                ));
            };
            module = *modules.get(inst.module.as_str()).ok_or_else(|| {
                format!(
                    "kept device {}: the testbench has no module {}",
                    item.device.join("."),
                    quoted(&inst.module)
                )
            })?;
        }
        match &module.body {
            Some(module::Body::Netlist(netlist)) => {
                let Some(dev) = netlist.devices.iter().find(|d| d.name == *leaf_name) else {
                    return Err(format!(
                        "kept device {}: {} has no device {}",
                        item.device.join("."),
                        module.name,
                        quoted(leaf_name)
                    ));
                };
                if !matches!(dev.kind, Some(device::Kind::Mosfet(_))) {
                    return Err(format!(
                        "kept device {}: {} of {} is not a MOSFET",
                        item.device.join("."),
                        quoted(leaf_name),
                        module.name
                    ));
                }
            }
            Some(module::Body::Cards(cards)) => {
                let Some(card) = cards
                    .cards
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(leaf_name))
                else {
                    return Err(format!(
                        "kept device {}: {} has no card {}",
                        item.device.join("."),
                        module.name,
                        quoted(leaf_name)
                    ));
                };
                let is_mosfet = match &card.element {
                    Some(circuit_rust_proto::ledare::cards::card::Element::Device(dev)) => {
                        let first = card.name.as_bytes().first().map(u8::to_ascii_lowercase);
                        first == Some(b'm')
                            || cell_classes.get(&dev.cell.to_ascii_lowercase()).copied()
                                == Some("mosfet")
                    }
                    _ => false,
                };
                if !is_mosfet {
                    return Err(format!(
                        "kept device {}: {} of {} is not a MOSFET",
                        item.device.join("."),
                        quoted(leaf_name),
                        module.name
                    ));
                }
            }
            None => {
                return Err(format!(
                    "kept device {}: {} has no device {}",
                    item.device.join("."),
                    module.name,
                    quoted(leaf_name)
                ));
            }
        }
    }
    Ok(())
}

/// Builds a simulation's [`Bindings`] from its driven fixture, its probes, a
/// look's saves and its `Kept` entries, its optional die gradient, and its
/// lowered [`DeckModel`];
/// of a fixture broken at a terminal, its break's `probe`, whose node and
/// series source it binds as the break's and never as the fixture's, nor
/// the net that the break adds; of a fixture that a look's `meters` meter,
/// each terminal's sources, as its meters (`Bindings.meters`), and never as
/// the fixture's, nor the nets that they add, a probe or a look's save of a
/// node that a meter carries up to the testbench's net that it is, and no
/// net inside an instance of such a node, which ngspice names as that net;
/// and of each of its readings, `readings`, resolved in its order, its nodes
/// and their weights (`Bindings.readings`).
#[allow(clippy::too_many_arguments)]
pub fn build_bindings(
    fixture: &ExtractedFixture,
    simulation: &Simulation,
    probe: Option<&Probe>,
    meters: Option<&Meters>,
    readings: &[sim_compile_reading::Reading],
    kept: &[Kept],
    gradient: Option<&Gradient>,
    deck: &DeckModel,
    pdk: &Process,
    cell_devices: &HashMap<String, Vec<String>>,
) -> Result<Bindings, String> {
    let modules: HashMap<&str, &Module> = fixture
        .testbench
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let top = *modules.get(fixture.testbench.top.as_str()).ok_or_else(|| {
        format!(
            "the testbench has no module {}",
            quoted(&fixture.testbench.top)
        )
    })?;

    // 1. Probes (in simulation.probes order), and a look's saves (in
    // simulation.saves order), each bound alike and apart.
    let bound_probes = simulation
        .probes
        .iter()
        .map(|probe| bound_path(fixture, deck, probe, meters))
        .collect::<Result<Vec<_>, _>>()?;
    let bound_saves = simulation
        .saves
        .iter()
        .map(|save| bound_path(fixture, deck, save, meters))
        .collect::<Result<Vec<_>, _>>()?;
    // Each reading's nodes, in their order, each bound as a probe's is, and
    // its ground's share unbound (readings.rs); an occurrence of a terminal
    // that a look's meter moves onto a node of its own bound to that node, the
    // meter's negative side, where the node that it was on is the positive
    // side (meters.rs, `Meters::own`).
    if readings.len() != simulation.readings.len() {
        return Err(format!(
            "a simulation of {} readings, resolved as {}",
            simulation.readings.len(),
            readings.len()
        ));
    }
    let mut bound_readings = Vec::with_capacity(readings.len());
    for reading in readings {
        let mut terms = Vec::with_capacity(reading.terms.len());
        for term in &reading.terms {
            // The meter's own node of a metered occurrence first, whatever the
            // node that it was on, the testbench's ground too, which no
            // vector holds where no meter moved it.
            let own = (term.occurrence.as_ref())
                .and_then(|occurrence| meters.and_then(|meters| meters.own(occurrence)));
            let own_path = |own: &str| -> Result<Vec<String>, String> {
                Ok(vec![deck.top.resolve_node(own)?.unwrap_or(own).to_string()])
            };
            let node = match (&term.node, own) {
                (None, None) => None,
                // A pin that was on the ground, on a node of the testbench's
                // own now, named so.
                (None, Some(own)) => Some(Bound {
                    name: vec![own.to_string()],
                    path: own_path(own)?,
                    ..Default::default()
                }),
                (Some(node), own) => {
                    let mut bound = match node.path() {
                        Some(path) => bound_path(fixture, deck, &path, meters)?,
                        None => Bound {
                            name: vec![node.node.clone()],
                            path: vec![
                                deck.top
                                    .resolve_node(&node.node)?
                                    .unwrap_or(node.node.as_str())
                                    .to_string(),
                            ],
                            ..Default::default()
                        },
                    };
                    if let Some(own) = own {
                        bound.path = own_path(own)?;
                    }
                    Some(bound)
                }
            };
            terms.push(Weighted {
                node: node.map_or_else(MessageField::none, MessageField::some),
                weight: term.weight,
                ..Default::default()
            });
        }
        bound_readings.push(Reading {
            terms,
            mean: reading.mean.clone(),
            ..Default::default()
        });
    }

    // 2 & 3. Top-level non-ground nets and top-level voltage sources.
    let grounds: HashSet<&str> = top
        .ports
        .iter()
        .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
        .map(|p| p.name.as_str())
        .collect();
    let mut bound_nets = Vec::new();
    let mut bound_sources = Vec::new();
    let mut broken: Option<Break> = None;
    let mut added: HashSet<&str> = probe
        .map(|probe| probe.added.iter().map(String::as_str).collect())
        .unwrap_or_default();
    added.extend(
        meters
            .iter()
            .flat_map(|meters| meters.added.iter().map(String::as_str)),
    );
    let metering: HashSet<&str> = meters
        .map(Meters::sources)
        .unwrap_or_default()
        .into_iter()
        .collect();
    let unsaved: HashSet<&str> = simulation.unsaved_nets.iter().map(String::as_str).collect();
    let mut meter_bounds: HashMap<&str, Bound> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &top.body {
        for net in &netlist.nets {
            if !grounds.contains(net.as_str())
                && !added.contains(net.as_str())
                && !unsaved.contains(net.as_str())
            {
                let deck_net = deck
                    .top
                    .resolve_node(net)?
                    .unwrap_or(net.as_str())
                    .to_string();
                bound_nets.push(Bound {
                    name: vec![net.clone()],
                    path: vec![deck_net],
                    ..Default::default()
                });
            }
        }
        for dev in &netlist.devices {
            if matches!(dev.kind, Some(device::Kind::VoltageSource(_))) {
                let spice = spice_writer::spice_name(dev, Some(pdk))?;
                let card = deck.top.find_card(&spice).ok_or_else(|| {
                    format!("top scope of deck lacks voltage source card {spice:?}")
                })?;
                let comp = deck
                    .top
                    .card_names
                    .get(&card.name)
                    .ok_or_else(|| format!("missing card component for {:?}", card.name))?;
                let bound = Bound {
                    name: vec![dev.name.clone()],
                    path: vec![comp.to_string()],
                    ..Default::default()
                };
                if metering.contains(dev.name.as_str()) {
                    meter_bounds.insert(dev.name.as_str(), bound);
                    continue;
                }
                match probe {
                    Some(probe) if probe.series == dev.name => {
                        let node = deck
                            .top
                            .resolve_node(&probe.node)?
                            .unwrap_or(probe.node.as_str())
                            .to_string();
                        broken = Some(Break {
                            node: MessageField::some(Bound {
                                name: vec![probe.node.clone()],
                                path: vec![node],
                                ..Default::default()
                            }),
                            source: MessageField::some(bound),
                            ..Default::default()
                        });
                    }
                    _ => bound_sources.push(bound),
                }
            }
        }
    }
    if probe.is_some() && broken.is_none() {
        return Err(format!(
            "{} has no series source of its break",
            quoted(&fixture.testbench.top)
        ));
    }
    // Each metered terminal's sources, in its pins' order.
    let mut bound_meters: Vec<Meter> = Vec::new();
    if let Some(meters) = meters {
        if meters.terms.len() != simulation.meters.len() {
            return Err(format!(
                "a simulation of {} meters, metered as {}",
                simulation.meters.len(),
                meters.terms.len()
            ));
        }
        for (path, sources) in &meters.terms {
            let mut found = Meter::default();
            for source in sources {
                let bound = meter_bounds.get(source.as_str()).ok_or_else(|| {
                    format!(
                        "{} has no source {} of the meter of {}",
                        quoted(&fixture.testbench.top),
                        quoted(source),
                        quoted(path)
                    )
                })?;
                found.sources.push(bound.clone());
            }
            bound_meters.push(found);
        }
    }

    // 4. Kept device quantities (in simulation.kept order).
    let mut bound_kept = Vec::with_capacity(kept.len());
    for item in kept {
        bound_kept.push(resolve_kept_vectors(
            item,
            top,
            &modules,
            gradient,
            deck,
            pdk,
            cell_devices,
        )?);
    }

    // 5 & 6. Parts and part_nets inside every top-level instance.
    let mut bound_parts = Vec::new();
    let mut bound_part_nets = Vec::new();
    if let Some(module::Body::Netlist(netlist)) = &top.body {
        for inst in &netlist.instances {
            let child_mod = *modules
                .get(inst.module.as_str())
                .ok_or_else(|| format!("the testbench has no module {}", quoted(&inst.module)))?;
            let (comp, child_scope) = descend_instance(deck, &deck.top, &inst.name)?;
            let name_prefix = vec![inst.name.clone()];
            let path_prefix = vec![comp];
            bound_parts.push(Bound {
                name: name_prefix.clone(),
                path: path_prefix.clone(),
                ..Default::default()
            });
            collect_parts_and_nets(
                child_mod,
                child_scope,
                &name_prefix,
                &path_prefix,
                fixture,
                &modules,
                gradient,
                deck,
                pdk,
                &mut bound_parts,
                &mut bound_part_nets,
            )?;
        }
    }

    // A node that a meter carries up is a port of each module on its way,
    // which ngspice names as the testbench's net that it joins: no net
    // inside an instance binds it.
    if let Some(meters) = meters {
        let mut lifted: HashSet<Vec<String>> = HashSet::new();
        for found in &meters.lifted {
            let mut scope = &deck.top;
            let mut path = Vec::with_capacity(found.inside.len() + 1);
            for instance in &found.inside {
                let (comp, child) = descend_instance(deck, scope, instance)?;
                path.push(comp);
                scope = child;
            }
            path.push(found.node.clone());
            lifted.insert(path);
        }
        bound_part_nets.retain(|bound| !lifted.contains(&bound.path));
    }

    // Keep `probes` in `simulation.probes` order, `saves` in `simulation.saves`
    // order and `kept` in `simulation.kept` order (as `index.proto` requires). Sort `nets`, `sources`, `parts`
    // (stably by `name`, preserving finger order for split MOSFETs), and
    // `part_nets` canonically so driven (`adapt::driven` canonicalizes the
    // package) and undriven simulations on the same fixture deduplicate to one
    // `Bindings` entry in `Compiled.bindings`.
    bound_nets.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));
    bound_sources.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));
    bound_parts.sort_by(|a, b| a.name.cmp(&b.name));
    bound_part_nets.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));

    Ok(Bindings {
        probes: bound_probes,
        nets: bound_nets,
        sources: bound_sources,
        kept: bound_kept,
        parts: bound_parts,
        part_nets: bound_part_nets,
        broken: broken.map_or_else(MessageField::none, MessageField::some),
        saves: bound_saves,
        meters: bound_meters,
        readings: bound_readings,
        ..Default::default()
    })
}

/// The binding of `path`, a probe's or a look's save's, to the node of
/// `deck` that the probe walk finds of it in `fixture`'s testbench: its
/// instances from the testbench and then its net, as the fixture spells
/// them, and its node's lowered path. Of a fixture that `meters` meter, the
/// walk is of the fixture as written, and a node that a meter carries up is
/// the testbench's net that it is, the meter's positive side.
fn bound_path(
    fixture: &ExtractedFixture,
    deck: &DeckModel,
    path: &str,
    meters: Option<&Meters>,
) -> Result<Bound, String> {
    let walked = meters.map_or(&fixture.testbench, |meters| &meters.written);
    let resolved = probed(walked, path)?;
    if let Some(net) =
        meters.and_then(|meters| meters.lifted(&resolved.instances(), &resolved.node))
    {
        let node = deck.top.resolve_node(net)?.unwrap_or(net).to_string();
        let mut name = resolved.inside;
        name.push(resolved.net);
        return Ok(Bound {
            name,
            path: vec![node],
            ..Default::default()
        });
    }
    let mut scope = &deck.top;
    let mut lowered = Vec::with_capacity(resolved.steps.len() + 1);
    for step in &resolved.steps {
        let (comp, child) = descend_instance(deck, scope, &step.instance)?;
        lowered.push(comp);
        scope = child;
    }
    let node = scope
        .resolve_node(&resolved.node)?
        .unwrap_or(resolved.node.as_str())
        .to_string();
    lowered.push(node);
    let mut name = resolved.inside;
    name.push(resolved.net);
    Ok(Bound {
        name,
        path: lowered,
        ..Default::default()
    })
}

fn descend_instance<'a>(
    deck: &'a DeckModel,
    scope: &DeckScope,
    instance_name: &str,
) -> Result<(String, &'a DeckScope), String> {
    let spice_inst = deck_words::instance_card(instance_name);
    let card = scope.find_card(&spice_inst).ok_or_else(|| {
        format!(
            "scope {:?} of deck has no instance card {spice_inst:?}",
            scope.name
        )
    })?;
    let comp = scope
        .card_names
        .get(&card.name)
        .ok_or_else(|| format!("missing card component for {:?}", card.name))?
        .to_string();
    let target = card
        .target
        .as_deref()
        .ok_or_else(|| format!("instance card {:?} has no subcircuit target", card.name))?;
    let child = deck.subckt(target).ok_or_else(|| {
        format!(
            "instance card {:?} targets unknown deck subcircuit {target:?}",
            card.name
        )
    })?;
    Ok((comp, child))
}

#[allow(clippy::too_many_arguments)]
fn resolve_kept_vectors(
    item: &Kept,
    top: &Module,
    modules: &HashMap<&str, &Module>,
    gradient: Option<&Gradient>,
    deck: &DeckModel,
    pdk: &Process,
    cell_devices: &HashMap<String, Vec<String>>,
) -> Result<Vectors, String> {
    if item.quantity != quantities::CHANNEL_CURRENT {
        return Err(format!(
            "unsupported kept quantity {}; only {} is supported",
            quoted(&item.quantity),
            quoted(quantities::CHANNEL_CURRENT)
        ));
    }
    let Some((leaf_name, instances)) = item.device.split_last() else {
        return Err("kept entry has an empty device path".to_string());
    };
    let mut module = top;
    let mut scope = &deck.top;
    let mut path_prefix = Vec::with_capacity(instances.len());
    for inst_name in instances {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return Err(format!(
                "kept device {}: {} has no instance {}",
                item.device.join("."),
                module.name,
                quoted(inst_name)
            ));
        };
        let Some(inst) = netlist.instances.iter().find(|i| i.name == *inst_name) else {
            return Err(format!(
                "kept device {}: {} has no instance {}",
                item.device.join("."),
                module.name,
                quoted(inst_name)
            ));
        };
        module = *modules.get(inst.module.as_str()).ok_or_else(|| {
            format!(
                "kept device {}: the testbench has no module {}",
                item.device.join("."),
                quoted(&inst.module)
            )
        })?;
        let (comp, child_scope) = descend_instance(deck, scope, inst_name)?;
        path_prefix.push(comp);
        scope = child_scope;
    }

    let cards: Vec<&DeckCard> = match &module.body {
        Some(module::Body::Netlist(netlist)) => {
            let Some(dev) = netlist.devices.iter().find(|d| d.name == *leaf_name) else {
                return Err(format!(
                    "kept device {}: {} has no device {}",
                    item.device.join("."),
                    module.name,
                    quoted(leaf_name)
                ));
            };
            if !matches!(dev.kind, Some(device::Kind::Mosfet(_))) {
                return Err(format!(
                    "kept device {}: {} of {} is not a MOSFET",
                    item.device.join("."),
                    quoted(leaf_name),
                    module.name
                ));
            }
            let by_device = netlist_device_cards(netlist, scope, pdk, gradient)?;
            by_device.get(&dev.name).cloned().ok_or_else(|| {
                format!(
                    "scope {:?} of deck has no card for {}",
                    scope.name, dev.name
                )
            })?
        }
        Some(module::Body::Cards(_)) => {
            let card = scope.find_card(leaf_name).ok_or_else(|| {
                format!(
                    "kept device {}: {} has no card {}",
                    item.device.join("."),
                    module.name,
                    quoted(leaf_name)
                )
            })?;
            let cell_classes = pdk_cell_classes(&pdk.descriptor);
            let is_mosfet = card.letter == 'm'
                || (card.letter == 'x'
                    && card
                        .target
                        .as_deref()
                        .and_then(|t| cell_classes.get(&t.to_ascii_lowercase()).copied())
                        == Some("mosfet"));
            if !is_mosfet {
                return Err(format!(
                    "kept device {}: {} of {} is not a MOSFET",
                    item.device.join("."),
                    quoted(leaf_name),
                    module.name
                ));
            }
            vec![card]
        }
        None => {
            return Err(format!(
                "kept device {}: {} has no device {}",
                item.device.join("."),
                module.name,
                quoted(leaf_name)
            ));
        }
    };

    let mut vectors = Vec::new();
    for card in cards {
        let comp = scope
            .card_names
            .get(&card.name)
            .ok_or_else(|| format!("missing card component for {:?}", card.name))?;
        let mut card_path = path_prefix.clone();
        card_path.push(comp.to_string());
        if card.letter == 'm' {
            vectors.push(channel_current_vector(card_path));
        } else if card.letter == 'x' {
            let cell = card
                .target
                .as_deref()
                .ok_or_else(|| format!("MOSFET card {:?} has no cell target", card.name))?;
            let devs = cell_devices
                .get(&cell.to_ascii_lowercase())
                .ok_or_else(|| {
                    format!(
                        "MOSFET card {:?} calls unknown cell {cell:?} (not in cell_devices)",
                        card.name
                    )
                })?;
            let expanded = cell_device_paths(&card_path, devs)
                .map_err(|err| format!("cell {cell:?} on card {:?}: {err}", card.name))?;
            for piece in expanded {
                if piece.device.as_bytes().first().map(u8::to_ascii_lowercase) == Some(b'm') {
                    vectors.push(channel_current_vector(piece.path));
                }
            }
        }
    }
    Ok(Vectors {
        vectors,
        ..Default::default()
    })
}

fn channel_current_vector(path: Vec<String>) -> Vector {
    Vector {
        quantity: quantities::CHANNEL_CURRENT.to_string(),
        path,
        kind: Kind::Current.as_str().to_string(),
        unit: Kind::Current.unit().to_string(),
        ..Default::default()
    }
}

/// Maps each device of `netlist` (by schematic device name) to the exact deck
/// card(s) `spice_writer::module_lines` allocated to it in `scope`, replaying
/// `spice_writer::Names::alloc` in `netlist.devices` order.
///
/// Replaying `Names::alloc` guarantees that a sibling device or child instance
/// whose SPICE name matches `<name>_f<index>` (e.g. an instance `M1_f0` beside
/// a gradient-split MOSFET `M1`) is never misattributed to `M1`: `M1_f0` stays
/// in `used_instances`, so `M1` receives `XM1_f0_1`, `XM1_f1`, etc., matching
/// the emitted deck verbatim.
fn netlist_device_cards<'a>(
    netlist: &Netlist,
    scope: &'a DeckScope,
    pdk: &Process,
    gradient: Option<&Gradient>,
) -> Result<HashMap<String, Vec<&'a DeckCard>>, String> {
    let mut used_instances = Vec::with_capacity(netlist.instances.len() + netlist.devices.len());
    for inst in &netlist.instances {
        used_instances.push(deck_words::instance_card(&inst.name));
    }
    let mut spice_names = Vec::with_capacity(netlist.devices.len());
    for dev in &netlist.devices {
        let sname = spice_writer::spice_name(dev, Some(pdk))?;
        used_instances.push(sname.clone());
        spice_names.push(sname);
    }
    let mut instance_names = spice_writer::Names::new(used_instances.iter().map(String::as_str));

    let mut by_device: HashMap<String, Vec<&'a DeckCard>> =
        HashMap::with_capacity(netlist.devices.len());
    for (dev, sname) in netlist.devices.iter().zip(spice_names.iter()) {
        if let Some(card) = scope.find_card(sname) {
            by_device.insert(dev.name.clone(), vec![card]);
            continue;
        }
        let Some(device::Kind::Mosfet(m)) = &dev.kind else {
            return Err(format!(
                "scope {:?} of deck has no card for {sname:?}",
                scope.name
            ));
        };
        let count = usize::try_from(i64::from(m.fingers) * i64::from(m.multiplier))
            .map_err(|_| format!("MOSFET {} finger count overflow", dev.name))?;
        let polarity = if m.polarity.as_known() == Some(Polarity::PMOS) {
            GradientPolarity::Pmos
        } else {
            GradientPolarity::Nmos
        };
        let shifts_threshold = gradient
            .is_some_and(|g| g.parameter == GradientParameter::Threshold && g.polarity == polarity);
        let mut cards = Vec::with_capacity(count);
        for index in 0..count {
            let finger = instance_names.alloc(&format!("{sname}_f{index}"));
            let card = scope.find_card(&finger).ok_or_else(|| {
                format!(
                    "scope {:?} of deck has no gradient finger card {finger:?} for {}",
                    scope.name, dev.name
                )
            })?;
            cards.push(card);
            if shifts_threshold {
                let _ = instance_names.alloc(&format!("V{finger}_gradient"));
            }
        }
        by_device.insert(dev.name.clone(), cards);
    }
    Ok(by_device)
}

#[allow(clippy::too_many_arguments)]
fn collect_parts_and_nets(
    module: &Module,
    scope: &DeckScope,
    name_prefix: &[String],
    path_prefix: &[String],
    fixture: &ExtractedFixture,
    modules: &HashMap<&str, &Module>,
    gradient: Option<&Gradient>,
    deck: &DeckModel,
    pdk: &Process,
    parts: &mut Vec<Bound>,
    part_nets: &mut Vec<Bound>,
) -> Result<(), String> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => {
            // Internal non-port nets of this netlist module.
            let ports: HashSet<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
            for net in &netlist.nets {
                if !ports.contains(net.as_str()) {
                    let node = scope.resolve_node(net)?.unwrap_or(net.as_str()).to_string();
                    let mut name = name_prefix.to_vec();
                    name.push(net.clone());
                    let mut path = path_prefix.to_vec();
                    path.push(node);
                    part_nets.push(Bound {
                        name,
                        path,
                        ..Default::default()
                    });
                }
            }
            // Devices inside this netlist module.
            let by_device = netlist_device_cards(netlist, scope, pdk, gradient)?;
            for dev in &netlist.devices {
                for card in &by_device[&dev.name] {
                    let comp = scope
                        .card_names
                        .get(&card.name)
                        .ok_or_else(|| format!("missing card component for {:?}", card.name))?;
                    let mut name = name_prefix.to_vec();
                    name.push(dev.name.clone());
                    let mut path = path_prefix.to_vec();
                    path.push(comp.to_string());
                    parts.push(Bound {
                        name,
                        path,
                        ..Default::default()
                    });
                }
            }
            // Child instances inside this netlist module.
            for inst in &netlist.instances {
                let child_mod = *modules.get(inst.module.as_str()).ok_or_else(|| {
                    format!("the testbench has no module {}", quoted(&inst.module))
                })?;
                let (comp, child_scope) = descend_instance(deck, scope, &inst.name)?;
                let mut child_name = name_prefix.to_vec();
                child_name.push(inst.name.clone());
                let mut child_path = path_prefix.to_vec();
                child_path.push(comp);
                parts.push(Bound {
                    name: child_name.clone(),
                    path: child_path.clone(),
                    ..Default::default()
                });
                collect_parts_and_nets(
                    child_mod,
                    child_scope,
                    &child_name,
                    &child_path,
                    fixture,
                    modules,
                    gradient,
                    deck,
                    pdk,
                    parts,
                    part_nets,
                )?;
            }
            Ok(())
        }
        Some(module::Body::Cards(_)) => {
            // After layout: bind each card that this module's places and
            // units name to the schematic device that they name, its
            // instances and then its own name (`X1.MN`, `X1` and `MN`), so
            // that the views join a card by Ledare's identity of the
            // device, several cards of one device among them: a place's
            // device, the last place of a card's, before a unit's, as the
            // views joined them before step 6 (`Join::extracted`). Cards in
            // the order that the places and then the units first name them.
            let mut order: Vec<&str> = Vec::new();
            let mut devices: HashMap<String, &str> = HashMap::new();
            if let Some((_, places)) = fixture.places.iter().find(|(m, _)| m == &module.name) {
                for place in places.iter().filter(|place| !place.instance.is_empty()) {
                    let card = place.instance.to_ascii_lowercase();
                    if !devices.contains_key(&card) {
                        order.push(place.instance.as_str());
                    }
                    devices.insert(card, place.device.as_str());
                }
            }
            if let Some(units) = fixture.units.get(&module.name) {
                for unit in units.iter().filter(|unit| !unit.instance.is_empty()) {
                    let card = unit.instance.to_ascii_lowercase();
                    if let std::collections::hash_map::Entry::Vacant(vacant) = devices.entry(card) {
                        order.push(unit.instance.as_str());
                        vacant.insert(unit.device.as_str());
                    }
                }
            }
            for card_name in order {
                if let Some(card) = scope.find_card(card_name) {
                    let comp = scope
                        .card_names
                        .get(&card.name)
                        .ok_or_else(|| format!("missing card component for {:?}", card.name))?;
                    let device = devices[&card_name.to_ascii_lowercase()];
                    if device.is_empty() || device.split('.').any(str::is_empty) {
                        return Err(format!(
                            "the card {} of {} names no schematic device ({})",
                            quoted(card_name),
                            quoted(&module.name),
                            quoted(device)
                        ));
                    }
                    let mut name = name_prefix.to_vec();
                    name.extend(device.split('.').map(str::to_string));
                    let mut path = path_prefix.to_vec();
                    path.push(comp.to_string());
                    parts.push(Bound {
                        name,
                        path,
                        ..Default::default()
                    });
                }
            }
            // After layout: bind each schematic net present in this extracted
            // module's nodes (matching `deck::inner_nets`).
            if let Some(schem_pkg) = fixture.schematics.get(&module.name) {
                collect_extracted_schematic_nets(
                    schem_pkg,
                    scope,
                    name_prefix,
                    path_prefix,
                    part_nets,
                )?;
            }
            Ok(())
        }
        None => Ok(()),
    }
}

fn collect_extracted_schematic_nets(
    schem_pkg: &Package,
    scope: &DeckScope,
    name_prefix: &[String],
    path_prefix: &[String],
    part_nets: &mut Vec<Bound>,
) -> Result<(), String> {
    let schem_modules: HashMap<&str, &Module> = schem_pkg
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let Some(&schem_top) = schem_modules.get(schem_pkg.top.as_str()) else {
        return Err(format!(
            "annotated schematic has no top module {}",
            quoted(&schem_pkg.top)
        ));
    };

    #[allow(clippy::too_many_arguments)]
    fn walk_schem(
        module: &Module,
        schem_modules: &HashMap<&str, &Module>,
        scope: &DeckScope,
        name_prefix: &[String],
        path_prefix: &[String],
        schem_insts: &mut Vec<String>,
        spice_prefix: &str,
        part_nets: &mut Vec<Bound>,
    ) -> Result<(), String> {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return Ok(());
        };
        let ports: HashSet<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
        for net in &netlist.nets {
            if !ports.contains(net.as_str()) {
                let extracted_node = format!("{spice_prefix}{net}");
                if scope.has_exact_node(&extracted_node) {
                    let mut name = name_prefix.to_vec();
                    name.extend(schem_insts.iter().cloned());
                    name.push(net.clone());
                    let mut path = path_prefix.to_vec();
                    path.push(extracted_node);
                    part_nets.push(Bound {
                        name,
                        path,
                        ..Default::default()
                    });
                }
            }
        }
        for inst in &netlist.instances {
            let Some(&child) = schem_modules.get(inst.module.as_str()) else {
                return Err(format!("KeyError: {}", quoted(&inst.module)));
            };
            schem_insts.push(inst.name.clone());
            let next_prefix = format!(
                "{spice_prefix}{}{}",
                deck_words::instance_card(&inst.name),
                deck_words::HIERARCHY
            );
            walk_schem(
                child,
                schem_modules,
                scope,
                name_prefix,
                path_prefix,
                schem_insts,
                &next_prefix,
                part_nets,
            )?;
            schem_insts.pop();
        }
        Ok(())
    }

    let mut schem_insts = Vec::new();
    walk_schem(
        schem_top,
        &schem_modules,
        scope,
        name_prefix,
        path_prefix,
        &mut schem_insts,
        "",
        part_nets,
    )
}
