// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Flat schematic net names, extracted node resolution, typed-card capacitors,
//! and unordered-pair wiring capacitances.
//!
//! Minimal copy of `ledare/circuit/net_names.rs` (`flat_nets`, `net`) and
//! `ledare/layout/names.py` / `parasitics.py` (`capacitors`, `capacitances`),
//! kept local because `//ledare/circuit:net_names_rust` restricts its
//! visibility to `symmetry` and `extraction`.

use std::collections::{HashMap, HashSet};
use std::fmt;

use circuit::devices;
use circuit_rust_proto::ledare::cards::card;
use circuit_rust_proto::ledare::{Cards, Device as Message, Module, Package, device::Kind, module};

/// Depth limit matching `net_names::LEVELS`.
const LEVELS: usize = 300;

/// Why reading flat schematic nets or parasitic capacitors failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NetNamesError(pub(crate) String);

impl fmt::Display for NetNamesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NetNamesError {}

/// An unordered pair of net names, canonicalized so `(a, b)` and `(b, a)` share
/// one key, matching `frozenset((a, b))`.
pub(crate) fn pair_key(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

/// The name in a flat netlist of net or device `name` of instance `instance`.
fn inside(instance: &str, name: &str) -> String {
    format!("X{instance}.{name}")
}

/// The net of a node of an extracted netlist whose nets are `nets`
/// (`names.py`'s `net`, `net_names.rs`'s `net`).
pub(crate) fn net(node: &str, nets: &HashSet<String>) -> String {
    if nets.contains(node) {
        return node.to_string();
    }
    let body = node.strip_suffix('\n').unwrap_or(node);
    let Some(dot) = body.rfind('.') else {
        return node.to_string();
    };
    let (head, tail) = (&body[..dot], &body[dot + 1..]);
    let mut rest = tail.chars();
    let lettered = rest.next().is_some_and(|c| c.is_ascii_lowercase());
    let digits = rest.as_str();
    if lettered
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !head.contains('\n')
    {
        head.to_string()
    } else {
        node.to_string()
    }
}

/// Checks that `device` has a PDK cell, matching `net_names.rs`'s `cell`.
fn check_cell(device: &Message) -> Result<(), NetNamesError> {
    match &device.kind {
        None => Err(NetNamesError(format!(
            "device {} has no kind",
            ledare_literals::quoted(&device.name)
        ))),
        Some(
            Kind::Mosfet(_) | Kind::PdkResistor(_) | Kind::PdkCapacitor(_) | Kind::PdkDiode(_),
        ) => Ok(()),
        Some(
            Kind::IdealResistor(_)
            | Kind::IdealCapacitor(_)
            | Kind::IdealInductor(_)
            | Kind::VoltageSource(_)
            | Kind::CurrentSource(_)
            | Kind::Vcvs(_)
            | Kind::Vccs(_)
            | Kind::Switch(_),
        ) => Err(NetNamesError("cell".to_string())),
    }
}

#[derive(Clone, Copy)]
struct Binding<'a> {
    prefix: usize,
    net: &'a str,
}

impl Binding<'_> {
    fn flat(self, path: &str) -> String {
        format!("{}{}", &path[..self.prefix], self.net)
    }
}

struct Frame<'a> {
    module: &'a Module,
    prefix: usize,
    outer: HashMap<&'a str, Binding<'a>>,
    next: usize,
    found: usize,
    below: usize,
}

fn bound<'a>(frame: &Frame<'a>, name: &'a str) -> Binding<'a> {
    frame.outer.get(name).copied().unwrap_or(Binding {
        prefix: frame.prefix,
        net: name,
    })
}

/// The nets of the flat netlist of `package`'s top module (`names.py`'s
/// `flat_nets`, `net_names.rs`'s `flat_nets`).
pub(crate) fn flat_nets(package: &Package) -> Result<HashSet<String>, NetNamesError> {
    let top_listed = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| NetNamesError(format!("package has no top module {}", package.top)))?;
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let module = |name: &str| {
        modules
            .get(name)
            .copied()
            .ok_or_else(|| NetNamesError(ledare_literals::quoted(name)))
    };
    let top = module(&package.top)?;
    let outer = top
        .ports
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                Binding {
                    prefix: 0,
                    net: &p.name,
                },
            )
        })
        .collect();
    let mut nets: HashSet<String> = HashSet::new();
    let mut devices_seen = 0usize;
    let mut prefix = String::new();
    let mut active: HashSet<*const Module> = HashSet::new();
    let mut empty: HashMap<*const Module, usize> = HashMap::new();
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut entering = Some(Frame {
        module: top,
        prefix: 0,
        outer,
        next: 0,
        found: 0,
        below: 0,
    });
    loop {
        if let Some(frame) = entering.take() {
            if stack.len() >= LEVELS || !active.insert(std::ptr::from_ref(frame.module)) {
                return Err(NetNamesError(
                    "maximum recursion depth exceeded".to_string(),
                ));
            }
            let Some(module::Body::Netlist(netlist)) = &frame.module.body else {
                return Err(NetNamesError(format!(
                    "{} has no netlist",
                    frame.module.name
                )));
            };
            for device in &netlist.devices {
                check_cell(device)?;
                let terminals = devices::terminals(device)
                    .map_err(|unsupported| NetNamesError(unsupported.0))?;
                for (_, terminal_net) in terminals {
                    nets.insert(bound(&frame, terminal_net).flat(&prefix));
                }
                devices_seen += 1;
            }
            stack.push(frame);
        }
        let level = stack.len();
        let Some(frame) = stack.last_mut() else {
            break;
        };
        let Some(module::Body::Netlist(netlist)) = &frame.module.body else {
            unreachable!("a frame on the stack has a netlist");
        };
        let Some(instance) = netlist.instances.get(frame.next) else {
            let done = stack.pop().expect("frame on stack");
            active.remove(&std::ptr::from_ref(done.module));
            if devices_seen == done.found {
                empty.insert(std::ptr::from_ref(done.module), done.below);
            }
            if let Some(parent) = stack.last_mut() {
                parent.below = parent.below.max(done.below + 1);
                prefix.truncate(parent.prefix);
            }
            continue;
        };
        frame.next += 1;
        let inner = module(&instance.module)?;
        if let Some(&below) = empty.get(&std::ptr::from_ref(inner))
            && level + below < LEVELS
        {
            frame.below = frame.below.max(below + 1);
            continue;
        }
        let frame = &*frame;
        let outer = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), bound(frame, &c.net)))
            .collect();
        prefix.push_str(&inside(&instance.name, ""));
        entering = Some(Frame {
            module: inner,
            prefix: prefix.len(),
            outer,
            next: 0,
            found: devices_seen,
            below: 0,
        });
    }
    if let Some(module::Body::Netlist(netlist)) = &top_listed.body {
        nets.extend(netlist.nets.iter().cloned());
    }
    Ok(nets)
}

/// The capacitors of an extracted netlist's typed `cards`: their two nodes and
/// value in femtofarads (`names.py`'s `capacitors`).
pub(crate) fn capacitors(cards: &Cards) -> Result<Vec<(String, String, f64)>, NetNamesError> {
    let mut found = Vec::new();
    for card in &cards.cards {
        let Some(card::Element::Capacitor(cap)) = &card.element else {
            continue;
        };
        let [a, b] = match cap.nets.as_slice() {
            [a, b] => [a, b],
            other if other.len() < 2 => {
                return Err(NetNamesError(format!(
                    "not enough values to unpack (expected 2, got {})",
                    other.len()
                )));
            }
            _ => {
                return Err(NetNamesError(
                    "too many values to unpack (expected 2)".to_string(),
                ));
            }
        };
        let femtofarads =
            circuit_cards::number(&cap.value, -15).map_err(|error| NetNamesError(error.0))?;
        found.push((a.clone(), b.clone(), femtofarads));
    }
    Ok(found)
}

/// Total wiring capacitance in farads for each unordered pair of resolved nets
/// (`parasitics.py`'s `capacitances`).
///
/// Femtofarads for each pair are summed starting from `0.0` in the order of
/// `cards.cards`, then scaled by `* 1e-15`, matching Python's arithmetic.
pub(crate) fn capacitances(
    cards: &Cards,
    nets: &HashSet<String>,
) -> Result<HashMap<(String, String), f64>, NetNamesError> {
    let mut totals: HashMap<(String, String), f64> = HashMap::new();
    for (a, b, femtofarads) in capacitors(cards)? {
        let key = pair_key(&net(&a, nets), &net(&b, nets));
        *totals.entry(key).or_insert(0.0) += femtofarads;
    }
    Ok(totals
        .into_iter()
        .map(|(pair, value)| (pair, value * 1e-15))
        .collect())
}
