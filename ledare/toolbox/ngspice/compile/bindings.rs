// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Resolving per-simulation [`Bindings`] (`probes`, `nets`, `sources`, `kept`,
//! `parts`, and `part_nets`) and `Kept` device quantities from a simulation's
//! own fixture and its lowered [`DeckModel`] (`proposals/pdk_packages.md`,
//! "The index" and "Ledare's names").

use std::collections::{HashMap, HashSet};

use buffa::UnknownFieldData;
use circuit_rust_proto::ledare::{Module, Package, device, module, port};
use compile_rust_proto::ledare::sim as compile;
use index_rust_proto::ledare::sim::{Bindings, Bound, Vectors};
use kept_rust_proto::ledare::sim::Kept;
use ledare_literals::quoted;
use sim_compile::adapt::{ExtractedFixture, Simulation};
use sim_compile::process::Process;
use sim_compile::spice_writer;
use sim_names::{Kind, cell_device_paths, probed, quantities};
use vector_rust_proto::ledare::sim::Vector;

use crate::deck_tables::{DeckCard, DeckModel, DeckScope, pdk_cell_classes};

/// Field number of `repeated Kept kept = 6` on `ledare.sim.Simulation`.
///
/// Until step 6.6 adds field 6 to `ledare/sim/compile/compile.proto`, the
/// batch compile program decodes it from buffa's preserved unknown fields so
/// `compile.proto` and all existing compile actions stay untouched.
pub const SIMULATION_KEPT_FIELD: u32 = 6;

/// Decodes `repeated Kept kept = 6` from `sim.__buffa_unknown_fields`.
///
/// # Errors
///
/// Returns an error if field 6 has a non-length-delimited wire type or its
/// bytes fail to decode as `ledare.sim.Kept`.
pub fn decode_kept(sim: &compile::Simulation) -> Result<Vec<Kept>, String> {
    let mut kept = Vec::new();
    for field in sim.__buffa_unknown_fields.iter() {
        if field.number == SIMULATION_KEPT_FIELD {
            let UnknownFieldData::LengthDelimited(bytes) = &field.data else {
                return Err(format!(
                    "Simulation field {SIMULATION_KEPT_FIELD} (kept) must be length-delimited"
                ));
            };
            let item = build_decode::decode::<Kept>(bytes)
                .map_err(|err| format!("decode Simulation.kept: {err}"))?;
            kept.push(item);
        }
    }
    Ok(kept)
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
                let Some(card) = cards.cards.iter().find(|c| c.name == *leaf_name) else {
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

/// Builds a simulation's [`Bindings`] from its driven fixture, its probes and
/// `Kept` entries, and its lowered [`DeckModel`].
pub fn build_bindings(
    fixture: &ExtractedFixture,
    simulation: &Simulation,
    kept: &[Kept],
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

    // 1. Probes (in simulation.probes order).
    let mut bound_probes = Vec::with_capacity(simulation.probes.len());
    for probe in &simulation.probes {
        let resolved = probed(&fixture.testbench, probe)?;
        let mut scope = &deck.top;
        let mut path = Vec::with_capacity(resolved.steps.len() + 1);
        for step in &resolved.steps {
            let (comp, child) = descend_instance(deck, scope, &step.instance)?;
            path.push(comp);
            scope = child;
        }
        let node = scope
            .resolve_node(&resolved.node)?
            .unwrap_or(resolved.node.as_str())
            .to_string();
        path.push(node);

        let mut name = resolved.inside;
        name.push(resolved.net);
        bound_probes.push(Bound {
            name,
            path,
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
    if let Some(module::Body::Netlist(netlist)) = &top.body {
        for net in &netlist.nets {
            if !grounds.contains(net.as_str()) {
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
                bound_sources.push(Bound {
                    name: vec![dev.name.clone()],
                    path: vec![comp.to_string()],
                    ..Default::default()
                });
            }
        }
    }

    // 4. Kept device quantities (in simulation.kept order).
    let mut bound_kept = Vec::with_capacity(kept.len());
    for item in kept {
        bound_kept.push(resolve_kept_vectors(
            item,
            top,
            &modules,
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
                deck,
                pdk,
                &mut bound_parts,
                &mut bound_part_nets,
            )?;
        }
    }

    Ok(Bindings {
        probes: bound_probes,
        nets: bound_nets,
        sources: bound_sources,
        kept: bound_kept,
        parts: bound_parts,
        part_nets: bound_part_nets,
        ..Default::default()
    })
}

fn descend_instance<'a>(
    deck: &'a DeckModel,
    scope: &DeckScope,
    instance_name: &str,
) -> Result<(String, &'a DeckScope), String> {
    let spice_inst = format!("X{instance_name}");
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

fn resolve_kept_vectors(
    item: &Kept,
    top: &Module,
    modules: &HashMap<&str, &Module>,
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
            let spice = spice_writer::spice_name(dev, Some(pdk))?;
            emitted_cards_for_device(scope, &spice)?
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

/// Finds the card(s) emitted in `scope` for a schematic device whose SPICE name
/// is `spice_name`: the single card when unsplit, or its numbered gradient
/// finger cards (`<spice_name>_f<index>`, with optional `_<n>` collision suffix
/// from `spice_writer::Names::alloc`) when split under a die gradient.
fn emitted_cards_for_device<'a>(
    scope: &'a DeckScope,
    spice_name: &str,
) -> Result<Vec<&'a DeckCard>, String> {
    if let Some(card) = scope.find_card(spice_name) {
        return Ok(vec![card]);
    }
    let expected_letter = spice_name
        .as_bytes()
        .first()
        .map(u8::to_ascii_lowercase)
        .map(char::from);
    let prefix_lower = format!("{}_f", spice_name.to_ascii_lowercase());
    let mut split: Vec<(usize, &DeckCard)> = scope
        .cards
        .iter()
        .filter_map(|card| {
            if Some(card.letter) != expected_letter {
                return None;
            }
            let lower = card.name.to_ascii_lowercase();
            let rest = lower.strip_prefix(&prefix_lower)?;
            let (idx_str, suffix) = match rest.split_once('_') {
                Some((a, b)) => (a, Some(b)),
                None => (rest, None),
            };
            if idx_str.is_empty() || !idx_str.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            if let Some(s) = suffix
                && (s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
            {
                return None;
            }
            let idx = idx_str.parse::<usize>().ok()?;
            Some((idx, card))
        })
        .collect();
    if split.is_empty() {
        return Err(format!(
            "scope {:?} of deck has no card for {spice_name:?}",
            scope.name
        ));
    }
    split.sort_by_key(|(idx, _)| *idx);
    Ok(split.into_iter().map(|(_, card)| card).collect())
}

#[allow(clippy::too_many_arguments)]
fn collect_parts_and_nets(
    module: &Module,
    scope: &DeckScope,
    name_prefix: &[String],
    path_prefix: &[String],
    fixture: &ExtractedFixture,
    modules: &HashMap<&str, &Module>,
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
            for dev in &netlist.devices {
                let spice = spice_writer::spice_name(dev, Some(pdk))?;
                for card in emitted_cards_for_device(scope, &spice)? {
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
                    deck,
                    pdk,
                    parts,
                    part_nets,
                )?;
            }
            Ok(())
        }
        Some(module::Body::Cards(_)) => {
            // After layout: bind the unique non-empty card names that this
            // module's places and units name (matching `Join::extracted` in
            // `ledare/view/spec/op.rs`).
            let mut seen_cards: HashSet<String> = HashSet::new();
            let mut card_names_in_order: Vec<&str> = Vec::new();
            if let Some((_, places)) = fixture.places.iter().find(|(m, _)| m == &module.name) {
                for place in places {
                    if !place.instance.is_empty()
                        && seen_cards.insert(place.instance.to_ascii_lowercase())
                    {
                        card_names_in_order.push(place.instance.as_str());
                    }
                }
            }
            if let Some(units) = fixture.units.get(&module.name) {
                for unit in units {
                    if !unit.instance.is_empty()
                        && seen_cards.insert(unit.instance.to_ascii_lowercase())
                    {
                        card_names_in_order.push(unit.instance.as_str());
                    }
                }
            }
            for card_name in card_names_in_order {
                if let Some(card) = scope.find_card(card_name) {
                    let comp = scope
                        .card_names
                        .get(&card.name)
                        .ok_or_else(|| format!("missing card component for {:?}", card.name))?;
                    let mut name = name_prefix.to_vec();
                    name.push(card_name.to_string());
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
            let next_prefix = format!("{spice_prefix}X{}.", inst.name);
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
