// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Floating gates: gates whose net no port of their module reaches through
//! MOSFET channels and resistors, so that nothing gives it a DC potential:
//! floating.py's `gates`, which validation calls, and its private steps,
//! `_Sets`, `_reach` and `_listed`, each with its Python's name without its
//! leading `_` (decisions/schematics.md, "A gate needs a path to a port
//! through channels and resistors").
//!
//! In a graph of a module's nets, each MOSFET's drain and source and each
//! resistor's ends are joined, and the module's ports are driven; a module
//! is checked with the modules that it places, which join their ports as
//! their own channels and resistors do, and a module of SPICE text joins
//! all of its ports. See floating.py for what each means.
//!
//! The Python's `_reach` recurses into each module that a module places;
//! here each module whose reach is being found is a frame of a stack of its
//! own ([`ReachCall`]), as `_reach`'s call holds it, taken in the Python's
//! order, so that no depth of calls follows from the depth of the
//! hierarchy, and a module that places itself, on which the Python
//! recurses until it raises a `RecursionError`, is [`Unsupported`].

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use circuit_rust_proto::ledare::{Instance, Module, device, module};

use crate::modules::{self, Modules};
use crate::{Missing, Unsupported};

/// How [`gates`] fails: a module that the package lacks, or a port that
/// an instance leaves unconnected, as the Python's lookups raise a
/// `KeyError`, or a module that places itself, on which it recurses until
/// it raises a `RecursionError` (proposals/done/procedural_schematics.md,
/// "Where the Python raises"). A package that validation finds no problem
/// in meets neither.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A module or a port's net that the package lacks.
    Missing(Missing),
    /// A module that places itself, through its children or directly.
    Unsupported(Unsupported),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Missing(missing) => write!(f, "{missing}"),
            Failure::Unsupported(unsupported) => write!(f, "{unsupported}"),
        }
    }
}

impl std::error::Error for Failure {}

impl From<Missing> for Failure {
    fn from(missing: Missing) -> Failure {
        Failure::Missing(missing)
    }
}

/// Ports or nets, each with the gates on them, by their paths in the
/// module ("M1", "X1/M2"), sorted.
type Gated = Vec<(Vec<String>, Vec<String>)>;

/// What a module's channels and resistors join, as a parent sees it:
/// `_Reach`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ModuleReach {
    /// The module's ports, in the groups that they join, in the order of
    /// each group's first port, each group's ports in their order, each
    /// with the gates on the group's nets.
    groups: Gated,
    /// The nets that no port reaches, with gates on them, each with those
    /// gates, sorted.
    floating: Gated,
}

impl ModuleReach {
    /// The reach of a module whose body is no netlist, as SPICE text's: all
    /// of its ports joined, the most that what it holds could join, with no
    /// gate of its own.
    fn joining(module: &Module) -> ModuleReach {
        let ports: Vec<String> = module.ports.iter().map(|port| port.name.clone()).collect();
        ModuleReach {
            groups: if ports.is_empty() {
                Vec::new()
            } else {
                vec![(ports, Vec::new())]
            },
            floating: Vec::new(),
        }
    }
}

/// Union-find over names: `_Sets`. Each set's root is its least name, as
/// a union makes the greater of two roots the lesser's child, whatever the
/// order of the unions.
#[derive(Debug, Default)]
struct Sets<'a> {
    parent: HashMap<&'a str, &'a str>,
}

impl<'a> Sets<'a> {
    /// `a`'s root, `a` added as a set of its own where it is new; each name
    /// on the way made its grandparent's child, as the Python halves the
    /// path.
    fn find(&mut self, a: &'a str) -> &'a str {
        let mut a = a;
        self.parent.entry(a).or_insert(a);
        loop {
            // Each parent is a name that the sets hold.
            let parent = self.parent.get(a).copied().unwrap_or(a);
            if parent == a {
                return a;
            }
            let grandparent = self.parent.get(parent).copied().unwrap_or(parent);
            self.parent.insert(a, grandparent);
            a = grandparent;
        }
    }

    /// Joins `a`'s set and `b`'s.
    fn union(&mut self, a: &'a str, b: &'a str) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent.insert(a.max(b), a.min(b));
        }
    }
}

/// A netlist module whose reach is being found: what the Python's call of
/// `_reach` holds when it comes to the module's instance `next`.
struct ReachCall<'a> {
    module: &'a Module,
    sets: Sets<'a>,
    /// Each net with gates on it, and those gates: the Python's dict,
    /// whose order its sorted results discard.
    gates: BTreeMap<&'a str, Vec<String>>,
    /// The instance that the module has come to.
    next: usize,
}

impl<'a> ReachCall<'a> {
    /// The module's nets, each a set of its own, joined by its devices'
    /// channels and resistors, with its MOSFETs' gates.
    fn new(module: &'a Module) -> ReachCall<'a> {
        let mut sets = Sets::default();
        for net in modules::nets(module) {
            sets.find(net);
        }
        let mut gates: BTreeMap<&'a str, Vec<String>> = BTreeMap::new();
        for found in modules::devices(module) {
            let Some(kind) = &found.kind else {
                continue;
            };
            // The terminals that a DC current flows between, and a
            // MOSFET's gate.
            match kind {
                device::Kind::Mosfet(m) => {
                    sets.union(&m.d, &m.s);
                    gates
                        .entry(m.g.as_str())
                        .or_default()
                        .push(found.name.clone());
                }
                device::Kind::PdkResistor(r) => sets.union(&r.a, &r.b),
                device::Kind::PdkCapacitor(_)
                | device::Kind::PdkDiode(_)
                | device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::VoltageSource(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_) => {}
                // A switch is a testbench's, and `gates` reads
                // manufacturable modules alone, which place no testbench:
                // no switch is a path.
                device::Kind::Switch(_) => {}
            }
        }
        ReachCall {
            module,
            sets,
            gates,
            next: 0,
        }
    }

    /// Joins the nets of `instance`'s ports as its module's reach, `child`,
    /// joins their ports, and puts each group's gates on the net of its
    /// first port. Fails with [`Missing`] for a port that the instance
    /// leaves unconnected, as `nets[port]` raises.
    fn join(&mut self, instance: &'a Instance, child: &ModuleReach) -> Result<(), Missing> {
        // `{c.port: c.net for c in instance.connections}`: of a port given
        // twice, the last.
        let nets: HashMap<&str, &'a str> = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        let net = |port: &str| {
            nets.get(port).copied().ok_or_else(|| {
                Missing(format!(
                    "the net of {}'s port {}",
                    instance.name,
                    ledare_literals::quoted(port)
                ))
            })
        };
        for (joined, on) in &child.groups {
            // A group has a port at least.
            let Some((head, rest)) = joined.split_first() else {
                continue;
            };
            let first = net(head)?;
            for port in rest {
                self.sets.union(first, net(port)?);
            }
            if !on.is_empty() {
                self.gates
                    .entry(first)
                    .or_default()
                    .extend(on.iter().map(|gate| format!("{}/{gate}", instance.name)));
            }
        }
        Ok(())
    }

    /// The module's reach, once each of its instances is joined.
    fn reach(mut self) -> ModuleReach {
        // Each root that a port is in, in the order of its first port, with
        // its ports.
        let mut groups: Vec<(&'a str, Vec<String>)> = Vec::new();
        let mut group_of: HashMap<&'a str, usize> = HashMap::new();
        let module: &'a Module = self.module;
        for port in &module.ports {
            let root = self.sets.find(&port.name);
            let at = *group_of.entry(root).or_insert_with(|| {
                groups.push((root, Vec::new()));
                groups.len() - 1
            });
            if let Some((_, joined)) = groups.get_mut(at) {
                joined.push(port.name.clone());
            }
        }
        let mut on_group: HashMap<&'a str, Vec<String>> = HashMap::new();
        let mut floating: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
        for (&net, on) in &self.gates {
            let root = self.sets.find(net);
            if group_of.contains_key(root) {
                on_group.entry(root).or_default().extend(on.iter().cloned());
            } else {
                floating.entry(root).or_default().push(net);
            }
        }
        let groups = groups
            .into_iter()
            .map(|(root, joined)| {
                let mut on = on_group.remove(root).unwrap_or_default();
                on.sort();
                (joined, on)
            })
            .collect();
        let mut parts: Vec<Vec<&'a str>> = floating
            .into_values()
            .map(|mut nets| {
                nets.sort();
                nets
            })
            .collect();
        parts.sort();
        let floating = parts
            .into_iter()
            .map(|nets| {
                let mut on: Vec<String> = nets
                    .iter()
                    .flat_map(|net| self.gates.get(net).into_iter().flatten().cloned())
                    .collect();
                on.sort();
                (nets.into_iter().map(str::to_string).collect(), on)
            })
            .collect();
        ModuleReach { groups, floating }
    }
}

/// Finds `module`'s reach, from those of the modules that it places,
/// which `found` keeps by name, and keeps it there: `_reach`. Fails with
/// [`Failure::Missing`] for a module that the package lacks or a port that
/// an instance leaves unconnected, and with [`Failure::Unsupported`] for a
/// module that places itself, each at the step at which the Python raises.
fn reach<'a>(
    module: &'a Module,
    modules: &Modules<'a>,
    found: &mut HashMap<&'a str, ModuleReach>,
) -> Result<(), Failure> {
    if found.contains_key(module.name.as_str()) {
        return Ok(());
    }
    if modules::netlist(module).is_none() {
        found.insert(module.name.as_str(), ModuleReach::joining(module));
        return Ok(());
    }
    let mut stack = vec![ReachCall::new(module)];
    // The names of the modules on the stack.
    let mut on_stack: HashSet<&str> = HashSet::from([module.name.as_str()]);
    while let Some(frame) = stack.last_mut() {
        let placing: &'a Module = frame.module;
        let Some(instance) = modules::instances(placing).get(frame.next) else {
            if let Some(done) = stack.pop() {
                let name = done.module.name.as_str();
                on_stack.remove(name);
                found.insert(name, done.reach());
            }
            continue;
        };
        let child = modules.named(&instance.module)?;
        if let Some(known) = found.get(child.name.as_str()) {
            frame.join(instance, known)?;
            frame.next += 1;
            continue;
        }
        if modules::netlist(child).is_none() {
            found.insert(child.name.as_str(), ModuleReach::joining(child));
            continue;
        }
        if on_stack.contains(child.name.as_str()) {
            return Err(Failure::Unsupported(Unsupported(format!(
                "module {} places itself, through {}",
                ledare_literals::quoted(&child.name),
                stack
                    .iter()
                    .map(|frame| frame.module.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" -> ")
            ))));
        }
        on_stack.insert(child.name.as_str());
        stack.push(ReachCall::new(child));
    }
    Ok(())
}

/// `items` as a list in words: "a", "a and b", "a, b and c": `_listed`.
/// No caller gives none.
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The floating gates of each manufacturable module of `modules`, a
/// problem for each part of its circuit that has gates and no port, naming
/// the module, the nets and the gates on them, in the modules' order.
/// `modules` is a valid package's: every module that one places is among
/// them, each of its ports connected, and none places itself; where one
/// isn't, it fails as [`reach`] does.
pub fn gates(modules: &Modules) -> Result<Vec<String>, Failure> {
    let mut found = HashMap::new();
    let mut problems = Vec::new();
    for (_, module) in modules.iter() {
        if module.kind != module::Kind::MANUFACTURABLE {
            continue;
        }
        let portless = if module.ports.is_empty() {
            "the module has no ports, so "
        } else {
            ""
        };
        reach(module, modules, &mut found)?;
        let Some(known) = found.get(module.name.as_str()) else {
            continue;
        };
        for (nets, on) in &known.floating {
            problems.push(format!(
                "{}: {portless}no port reaches net{} {} through MOSFET channels or \
                 resistors, {} the gate{} of {} on {} float{}",
                module.name,
                if nets.len() > 1 { "s" } else { "" },
                listed(nets),
                if portless.is_empty() { "so" } else { "and" },
                if on.len() > 1 { "s" } else { "" },
                listed(on),
                if nets.len() == 1 { "it" } else { "them" },
                if on.len() > 1 { "" } else { "s" },
            ));
        }
    }
    Ok(problems)
}

#[cfg(test)]
#[path = "floating_tests.rs"]
mod tests;
