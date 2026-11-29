// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What every check that reads the electromigration check's pool records of
//! its readings in its report, as pool_measuring.py records it: what the
//! spec declares and refuses (`declared`), how many of the devices that the
//! check holds the block has (`count`), and why the check has nothing to
//! measure (`unchecked`).

use std::collections::{HashMap, HashSet};

use circuit::devices::{self, Kind};
use circuit_rust_proto::ledare::module::Body;
use circuit_rust_proto::ledare::{Module, Netlist, Package};

use crate::{Raised, Readings};

/// What a report records of what the spec declares and refuses, as
/// pool_measuring.py's `declare` records it: none for a block without a
/// spec.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    /// Its DC states and activities, for people.
    pub declared: Vec<String>,
    /// Why it declares no DC state, or "".
    pub no_operating_point: String,
    /// Why it declares no activity, or "".
    pub no_activity: String,
}

/// What `readings` say that the spec declares and refuses, as a report
/// records it.
pub fn declared(readings: &Readings<'_>) -> Declared {
    if !readings.given() {
        return Declared::default();
    }
    Declared {
        declared: readings.declared(),
        no_operating_point: readings.no_operating_point().unwrap_or("").to_string(),
        no_activity: readings.no_activity().unwrap_or("").to_string(),
    }
}

/// The netlist of `module`, an empty one where its body is another, as
/// Python's `module.netlist` reads it.
pub fn netlist(module: &Module) -> Option<&Netlist> {
    match &module.body {
        Some(Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

/// `package`'s modules by name, a later one of a name in an earlier one's
/// place, as `{module.name: module for module in package.modules}`.
pub fn modules(package: &Package) -> HashMap<&str, &Module> {
    package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect()
}

/// A count of a hierarchy's devices, which may be past any machine integer
/// where modules place many instances of others, as Python's int holds it:
/// unsigned, of 64-bit limbs, least significant first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Count(Vec<u64>);

impl Count {
    /// `n`.
    pub fn of(n: u64) -> Count {
        if n == 0 {
            Count(Vec::new())
        } else {
            Count(vec![n])
        }
    }

    /// `self + other`.
    pub fn add(&mut self, other: &Count) {
        let mut carry = 0u64;
        for k in 0..self.0.len().max(other.0.len()) {
            if k == self.0.len() {
                self.0.push(0);
            }
            let (sum, first) = self.0[k].overflowing_add(other.0.get(k).copied().unwrap_or(0));
            let (sum, second) = sum.overflowing_add(carry);
            self.0[k] = sum;
            carry = u64::from(first) + u64::from(second);
        }
        if carry != 0 {
            self.0.push(carry);
        }
    }

    pub fn is_zero(&self) -> bool {
        self.0.iter().all(|&limb| limb == 0)
    }

    /// The count as a report's int32 field takes it, as protobuf's Python
    /// assigns it: a ValueError, "Value out of range: <n>", past int32.
    pub fn int32(&self) -> Result<i32, Raised> {
        let small = match self.0.as_slice() {
            [] => Some(0),
            [one] => i32::try_from(*one).ok(),
            _ => None,
        };
        small.ok_or_else(|| {
            Raised::new(
                crate::Class::ValueError,
                format!("Value out of range: {self}"),
            )
        })
    }
}

impl std::fmt::Display for Count {
    /// In decimal, as Python's int prints.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const CHUNK: u64 = 10_000_000_000_000_000_000;
        let mut limbs: Vec<u64> = self.0.clone();
        let mut chunks: Vec<u64> = Vec::new();
        while limbs.iter().any(|&l| l != 0) {
            let mut rest: u128 = 0;
            for limb in limbs.iter_mut().rev() {
                let value = (rest << 64) | u128::from(*limb);
                *limb = (value / u128::from(CHUNK)) as u64;
                rest = value % u128::from(CHUNK);
            }
            chunks.push(rest as u64);
        }
        match chunks.split_last() {
            None => f.write_str("0"),
            Some((first, rest)) => {
                write!(f, "{first}")?;
                for chunk in rest.iter().rev() {
                    write!(f, "{chunk:019}")?;
                }
                Ok(())
            }
        }
    }
}

/// How many devices of `kinds` `package`'s top module has, at every level
/// of its hierarchy, as pool_measuring.py's `count` counts them, which
/// raised a KeyError for a module that the package lacks, the first in the
/// order in which it walked them, and recursed without end around a cycle
/// of modules; walked here with a stack of the modules entered, and each
/// module's count kept, as a module that many instances place costs its
/// count once, and counted as far as the hierarchy multiplies it.
pub fn count(package: &Package, kinds: &[Kind]) -> Result<Count, Raised> {
    let modules = modules(package);
    let mut counted: HashMap<&str, Count> = HashMap::new();
    // The modules being counted, outermost first, each with its count so
    // far and the next of its instances to count.
    let mut entered: Vec<(&str, Count, usize)> = Vec::new();
    let mut within: HashSet<&str> = HashSet::new();
    let own = |name: &str| -> Result<Count, Raised> {
        let module = modules.get(name).ok_or_else(|| Raised::key(name))?;
        Ok(Count::of(netlist(module).map_or(0, |netlist| {
            netlist
                .devices
                .iter()
                .filter(|device| devices::kind(device).is_some_and(|k| kinds.contains(&k)))
                .count() as u64
        })))
    };
    entered.push((package.top.as_str(), own(&package.top)?, 0));
    within.insert(package.top.as_str());
    loop {
        let name = entered.last().expect("a module being counted").0;
        let next = entered.last().expect("a module being counted").2;
        let module = modules[name];
        let instances = netlist(module).map_or(&[][..], |netlist| &netlist.instances[..]);
        if let Some(inner) = instances.get(next) {
            entered.last_mut().expect("a module being counted").2 += 1;
            let inner = inner.module.as_str();
            if let Some(found) = counted.get(inner) {
                entered
                    .last_mut()
                    .expect("a module being counted")
                    .1
                    .add(found);
            } else if within.contains(inner) {
                return Err(Raised::recursion());
            } else {
                entered.push((inner, own(inner)?, 0));
                within.insert(inner);
            }
            continue;
        }
        let (name, total, _) = entered.pop().expect("a module being counted");
        within.remove(name);
        match entered.last_mut() {
            Some(outer) => outer.1.add(&total),
            None => return Ok(total),
        }
        counted.insert(name, total);
    }
}

/// What a report records of why `target`'s check has nothing to measure,
/// as pool_measuring.py's `unchecked` records it: whether the PDK answers
/// the hazard unchecked (`unanswered`, by which the test waives the target's
/// opt-out), and why, or "": of a block that has what the check holds
/// (`held`, whether the report counts any), a block without a spec
/// (`given` false) or a spec that declares no DC state and no activity, as
/// `declared` records it; and `pdk`, whose answer to the hazard is
/// `answer`, by the field of its oneof that it sets, answering it
/// unchecked, for `reason`.
#[allow(clippy::too_many_arguments)]
pub fn unchecked(
    declared: &Declared,
    given: bool,
    pdk: &str,
    answer: Option<&str>,
    reason: &str,
    target: &str,
    held: bool,
) -> (bool, String) {
    let unanswered = answer == Some("unchecked");
    let why = if held && !given {
        format!("{target} has no spec")
    } else if held && declared.declared.is_empty() {
        format!(
            "its spec declares no DC state and no activity: {}; {}",
            declared.no_operating_point, declared.no_activity
        )
    } else if unanswered {
        format!("{pdk} answers it unchecked: {reason}")
    } else {
        String::new()
    };
    (unanswered, why)
}
