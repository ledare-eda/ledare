// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Experimental passive array model. Each resistor component must have
//! its own port. Use the approximate device capacitances only to choose
//! the wires. Keep every extracted unit in the simulation.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Cards, Module, device};

use super::{Guard, Plan, Source, emit, worth_using};

mod flow;

#[cfg(test)]
mod tests;

/// One entry per schematic capacitor class.
pub struct Class {
    /// Cell used by the schematic.
    pub cell: String,
    /// Corresponding extracted cell, or empty for the same cell.
    pub extracted_cell: String,
    /// Typical nominal capacitance per area in F/m².
    pub density: f64,
}

/// A candidate passing the nominal loss and size screens.
pub struct Model {
    /// All original device cards reconnected to coarser wires.
    pub cards: Cards,
    /// Worst normalized change in the second admittance coefficient.
    pub loss: f64,
    /// Worst change in that coefficient per farad on the driven port.
    pub seconds: f64,
}

impl Source<'_> {
    /// Try reducing an array of PDK capacitors. Each extracted unit's
    /// name maps to a slash-separated device path in the schematic.
    /// Return None for other circuits, inaccessible internal observations,
    /// or if the result does not meet the accuracy and savings screens.
    ///
    /// # Errors
    ///
    /// As for [Self::model], plus inconsistent unit or class metadata.
    pub fn plates(
        &self,
        module: &Module,
        units: &BTreeMap<String, String>,
        classes: &BTreeMap<String, Class>,
    ) -> Result<Option<Model>, String> {
        if !self.fingers.is_empty() || units.is_empty() {
            return Ok(None);
        }
        let (plan, anchors) = self.unordered(module, Guard::None)?;
        let n = plan.graph.len();
        let k = plan.nets.len();
        if !(2..=24).contains(&k)
            || n > 4_000_000 / k
            || n < k + 100
            || module.ports.len() != k
            || !module
                .ports
                .iter()
                .all(|p| plan.nets.contains_key(p.name.as_str()))
            || self
                .observed
                .iter()
                .any(|name| !plan.nets.contains_key(name.as_str()))
        {
            return Ok(None);
        }
        let plan = plan.ordered(anchors);
        // Both the charge calibration and its fallback select a model
        // for the whole array. Never break ties by choosing one plate.
        if !plan.order.families.is_empty() || !plan.order.between.is_empty() {
            return Ok(None);
        }
        let Some(charges) = charges(self, &plan, units, classes)? else {
            return Ok(None);
        };
        let wires: Vec<_> = plan
            .order
            .wires
            .iter()
            .map(|&root| &plan.nets[root])
            .zip(charges)
            .map(|(nodes, charge)| flow::Wire {
                edges: plan.edges(nodes),
                charge,
            })
            .collect();
        let Some(array) = flow::Array::new(&wires) else {
            return Ok(None);
        };
        // Tighten the protection of edges carrying other ports' charging
        // currents before abandoning this model.
        for threshold in [0.01, 0.005, 0.0025, 0.001, 0.0005] {
            let Some(candidate) = array.try_fit(threshold) else {
                continue;
            };
            let mut rewrite = emit::Rewrite::default();
            for (nodes, fit) in plan
                .order
                .wires
                .iter()
                .map(|&root| &plan.nets[root])
                .zip(candidate.fits)
            {
                rewrite.insert(nodes, fit);
            }
            let cards = rewrite.finish(plan.cards)?;
            if worth_using(
                n,
                plan.cards.cards.len(),
                circuit_cards::nodes(module, &cards).len(),
                cards.cards.len(),
            ) {
                return Ok(Some(Model {
                    cards,
                    loss: candidate.loss,
                    seconds: candidate.seconds,
                }));
            }
        }
        Ok(None)
    }
}

// Q = C H, where H gives every node the voltage of its wire's port.
// Intra-wire capacitors make no contribution to Q. They are still
// reconnected in the model. Index by wire, driven port, local node.
fn charges(
    source: &Source<'_>,
    plan: &Plan<'_>,
    units: &BTreeMap<String, String>,
    classes: &BTreeMap<String, Class>,
) -> Result<Option<Vec<flow::Matrix>>, String> {
    let flat = net_names::schematic_devices_with_paths(source.schematic).map_err(|e| e.words)?;
    let mut remaining = BTreeMap::new();
    for d in &flat {
        let Some(device::Kind::PdkCapacitor(cap)) = &d.message.kind else {
            return Ok(None);
        };
        let class = classes
            .get(&cap.device_class)
            .ok_or_else(|| format!("unrecognized capacitor class {}", cap.device_class))?;
        let cell = if class.extracted_cell.is_empty() {
            &class.cell
        } else {
            &class.extracted_cell
        };
        let value = class.density * 1e-18 * cap.width_nm as f64 * cap.length_nm as f64;
        if cap.cell != class.cell
            || cell.is_empty()
            || cap.multiplier <= 0
            || cap.width_nm <= 0
            || cap.length_nm <= 0
            || !value.is_finite()
            || value <= 0.
        {
            return Err(format!("invalid plate model for {}", d.path));
        }
        remaining.insert(&d.path, (cap.multiplier, &d.device.nets, cell, value));
    }
    let names = &plan.order.wires;
    let mut index = BTreeMap::new();
    let mut q = Vec::new();
    for (wire, nodes) in plan
        .order
        .wires
        .iter()
        .map(|&root| &plan.nets[root])
        .enumerate()
    {
        for (i, &node) in nodes.iter().enumerate() {
            index.insert(node, (wire, i));
        }
        q.push(vec![vec![0.; nodes.len()]; names.len()]);
    }
    let mut seen = 0;
    let mut caps = Vec::new();
    for card in &plan.cards.cards {
        let (nets, c) = match card.element.as_ref().expect("checked element") {
            Element::Resistor(_) => continue,
            Element::Capacitor(rc) => (
                &rc.nets,
                circuit_cards::number(&rc.value, 0).map_err(|e| e.to_string())?,
            ),
            Element::Device(d) => {
                let owner = units
                    .get(&card.name)
                    .ok_or_else(|| format!("missing plate unit {}", card.name))?;
                let Some((count, nets, cell, value)) = remaining.get_mut(owner) else {
                    return Err(format!("unknown capacitor {owner}"));
                };
                if *count == 0
                    || &d.cell != *cell
                    || d.nets.len() != 2
                    || !d
                        .nets
                        .iter()
                        .map(|n| names[index[n.as_str()].0])
                        .eq(nets.iter().map(String::as_str))
                {
                    return Err(format!("{} is not a unit of {owner}", card.name));
                }
                seen += 1;
                *count -= 1;
                (&d.nets, *value)
            }
        };
        let a = index[nets[0].as_str()];
        let b = index[nets[1].as_str()];
        if a.0 != b.0 {
            caps.push((a.min(b), a.max(b), c));
        }
    }
    if seen != units.len() || remaining.values().any(|v| v.0 != 0) {
        return Err("unresolved capacitor units".into());
    }
    caps.sort_unstable_by(|a, b| {
        (a.0, a.1)
            .cmp(&(b.0, b.1))
            .then_with(|| a.2.total_cmp(&b.2))
    });
    for ((i, a), (j, b), value) in caps {
        q[i][i][a] += value;
        q[i][j][a] -= value;
        q[j][j][b] += value;
        q[j][i][b] -= value;
    }
    Ok(Some(q))
}
