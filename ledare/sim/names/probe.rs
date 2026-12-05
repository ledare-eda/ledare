// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The probe walk resolving a probe to a node by circuit path, without
//! ngspice's naming or any PDK vocabulary (proposals/pdk_packages.md,
//! "Ledare's names", user's decision 26).

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::{Module, Package, module};

use crate::cards::CardBody;
use crate::identity::{Identity, NameError, Role};

/// One instance traversal step during a probe walk: `instance` placed inside
/// `module`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstanceStep {
    pub module: String,
    pub instance: String,
}

/// The net that a probe's path names inside an instance of a testbench,
/// resolved by circuit path without ngspice names:
///
/// - `inside` and `net` record the caller's spelling split into instance names
///   and net name (matching `FixtureView`'s `Probe` and `Result`'s keying: in
///   an extracted block `DUT` with node `XX1.mid`, probing `DUT.X1.mid` yields
///   `inside = ["DUT", "X1"]` and `net = "mid"`, while probing `DUT.XX1.mid`
///   yields `inside = ["DUT"]` and `net = "XX1.mid"`).
/// - `steps` and `node` record the actual module instances traversed and the
///   whole node name inside the innermost module (`steps = [DUT]` and
///   `node = "XX1.mid"` for both `DUT.X1.mid` and `DUT.XX1.mid`), keeping the
///   extracted body's node as one component (user's decision 26).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProbedNode {
    pub inside: Vec<String>,
    pub net: String,
    pub steps: Vec<InstanceStep>,
    pub node: String,
}

impl ProbedNode {
    /// The actual circuit instance names traversed from the top module,
    /// outermost first.
    #[must_use]
    pub fn instances(&self) -> Vec<&str> {
        self.steps.iter().map(|s| s.instance.as_str()).collect()
    }

    /// The default Ledare path `[instances..., node]`, valid when no instance
    /// along `steps` was kept whole by a neighbour collision under the card
    /// rule.
    #[must_use]
    pub fn path(&self) -> Vec<String> {
        let mut out: Vec<String> = self.steps.iter().map(|s| s.instance.clone()).collect();
        out.push(self.node.clone());
        out
    }

    /// Resolves the Ledare path by mapping each `(module, instance)` step
    /// through `card` (for example, looking up `X<instance>` in that module's
    /// [`crate::cards::CardNames`]) and appending `self.node`.
    ///
    /// # Errors
    ///
    /// Propagates any [`NameError`] returned by `card`.
    pub fn path_with<F>(&self, mut card: F) -> Result<Vec<String>, NameError>
    where
        F: FnMut(&str, &str) -> Result<String, NameError>,
    {
        let mut out = Vec::with_capacity(self.steps.len() + 1);
        for step in &self.steps {
            out.push(card(&step.module, &step.instance)?);
        }
        out.push(self.node.clone());
        Ok(out)
    }

    /// Builds the voltage [`Identity`] for `role` using [`ProbedNode::path`].
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if any path component is empty.
    pub fn identity(&self, role: Role) -> Result<Identity, NameError> {
        Identity::voltage(role, self.path())
    }

    /// Builds the voltage [`Identity`] for `role` using
    /// [`ProbedNode::path_with`].
    ///
    /// # Errors
    ///
    /// Propagates any [`NameError`] from `card` or identity validation.
    pub fn identity_with<F>(&self, role: Role, card: F) -> Result<Identity, NameError>
    where
        F: FnMut(&str, &str) -> Result<String, NameError>,
    {
        Identity::voltage(role, self.path_with(card)?)
    }
}

/// Walks `package` to resolve `probe`, calling `nodes_of(module)` for any
/// non-netlist module encountered to obtain its node set without reading any
/// PDK vocabulary. Return `Ok(Some(nodes))` for a module with a card body
/// (external or extracted) and `Ok(None)` for a primitive leaf with no body.
///
/// The walk matches `ledare/sim/compile/probed.rs::probed_with`:
/// - a module's net of the remaining name comes before an instance of the next
///   segment;
/// - a port inside an instance is refused (its node is the parent's net);
/// - a net of the top testbench itself is refused (always saved);
/// - in a non-netlist body (external/extracted), a nested path tries
///   `rest[k..]` prefixed by `X<p>` for `p` in `rest[..k]` for
///   `k = 0..rest.len()`, returning the matched flat node as one whole
///   component `ProbedNode::node`.
///
/// # Errors
///
/// Returns the refusal message in the same wording as
/// `ledare/sim/compile/probed.rs::probed_with`.
pub fn probed_with<F>(package: &Package, probe: &str, mut nodes_of: F) -> Result<ProbedNode, String>
where
    F: FnMut(&Module) -> Result<Option<HashSet<String>>, String>,
{
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut module = *modules
        .get(package.top.as_str())
        .ok_or_else(|| format!("the testbench has no top module {:?}", package.top))?;
    let parts: Vec<&str> = probe.split('.').collect();
    let mut steps: Vec<InstanceStep> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let rest = &parts[index..];
        let joined = rest.join(".");
        if !steps.is_empty() && module.ports.iter().any(|p| p.name == joined) {
            return Err(format!(
                "probe {}: {} is a port of {}; probe the net that it is connected to",
                ledare_literals::quoted(probe),
                ledare_literals::quoted(&joined),
                module.name
            ));
        }
        if let Some(module::Body::Netlist(netlist)) = &module.body {
            if netlist.nets.iter().any(|net| net == &joined) {
                if steps.is_empty() {
                    return Err(format!(
                        "probe {} is not inside an instance; the testbench's own nets are always saved",
                        ledare_literals::quoted(probe)
                    ));
                }
                return Ok(ProbedNode {
                    inside: parts[..index].iter().map(|s| (*s).to_string()).collect(),
                    net: joined.clone(),
                    steps,
                    node: joined,
                });
            }
            let Some(instance) = netlist.instances.iter().find(|i| i.name == *part) else {
                return Err(format!(
                    "probe {}: {} has no instance {} or net {}",
                    ledare_literals::quoted(probe),
                    module.name,
                    ledare_literals::quoted(part),
                    ledare_literals::quoted(&joined)
                ));
            };
            steps.push(InstanceStep {
                module: module.name.clone(),
                instance: (*part).to_string(),
            });
            module = *modules.get(instance.module.as_str()).ok_or_else(|| {
                format!(
                    "probe {}: the testbench has no module {:?}",
                    ledare_literals::quoted(probe),
                    instance.module
                )
            })?;
        } else if let Some(nodes) = nodes_of(module)? {
            for k in 0..rest.len() {
                let net = rest[k..].join(".");
                let mut node_parts: Vec<String> =
                    rest[..k].iter().map(|p| format!("X{p}")).collect();
                node_parts.push(net.clone());
                let node = node_parts.join(".");
                if nodes.contains(&node) {
                    return Ok(ProbedNode {
                        inside: parts[..index + k]
                            .iter()
                            .map(|s| (*s).to_string())
                            .collect(),
                        net,
                        steps,
                        node,
                    });
                }
            }
            return Err(format!(
                "probe {}: {} has no net {}",
                ledare_literals::quoted(probe),
                module.name,
                ledare_literals::quoted(&joined)
            ));
        } else {
            return Err(format!(
                "probe {}: {} has no instance {} or net {}",
                ledare_literals::quoted(probe),
                module.name,
                ledare_literals::quoted(part),
                ledare_literals::quoted(&joined)
            ));
        }
    }
    Err(format!(
        "probe {} is an instance, not a net",
        ledare_literals::quoted(probe)
    ))
}

/// Walks `package` to resolve `probe`, obtaining the node set of each
/// non-netlist module from its stand-in [`CardBody`] in `bodies` and its
/// module ports, without parsing SPICE text or reading any PDK vocabulary.
///
/// A module with `body: None` and no entry in `bodies` is treated as a
/// primitive leaf with no internal nets.
///
/// # Errors
///
/// Returns a refusal message if the probe fails resolution or if an external
/// SPICE module reached during the walk has no entry in `bodies`.
pub fn probed_with_bodies(
    package: &Package,
    probe: &str,
    bodies: &HashMap<String, CardBody>,
) -> Result<ProbedNode, String> {
    probed_with(package, probe, |module| {
        if let Some(body) = bodies.get(&module.name) {
            return Ok(Some(
                body.nodes(module.ports.iter().map(|p| p.name.as_str())),
            ));
        }
        if matches!(&module.body, Some(module::Body::ExternalSpice(_))) {
            return Err(format!(
                "probe {}: module {} has no typed card body",
                ledare_literals::quoted(probe),
                module.name
            ));
        }
        Ok(None)
    })
}
