// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which devices of a Monte Carlo sample draw mismatch
//! (`ledare.sim.MismatchMask`; proposals/done/mismatch_budget.md, "Compiler
//! boundary contract"), held to the same contract for every caller of the
//! deck compiler: a mask's paths' syntax and order wherever one is made
//! ([`MismatchMask::from_proto`], [`MismatchMask::only`] and
//! [`MismatchMask::without`], so that no mask is of another syntax), a mask
//! of a Monte Carlo sample of mismatch alone (adapt.rs and deck.rs), each
//! path's existence and the extracted blocks' pools taken whole on the
//! fixture as its caller gives it, before a drive, a break or a meter edits it
//! ([`check`], called by deck.rs's `compile_simulation` and batch.rs), and
//! which devices draw where the netlister deals ([`MismatchMask::selects`],
//! netlister.rs).

use std::collections::{HashMap, HashSet};

use circuit_names::is_name;
use circuit_references::{INSIDE, Leaf, Reference};
use circuit_rust_proto::ledare::{Module, module};
use compile_rust_proto::ledare::sim as compile;
use ledare_literals::quoted;

use crate::adapt::ExtractedFixture;
use crate::mismatch::Unit;

/// The refusal of a mask of a condition that is no Monte Carlo sample of
/// mismatch.
pub const NO_SAMPLE: &str =
    "a mismatch mask is a Monte Carlo sample's, of mismatch, and the condition is no such sample";

/// The form of a mask's path, as a refusal shows it.
pub const PATH_FORM: &str = "a mismatch mask's path is the instances that hold what it names, \
     outermost first, each followed by /, then a device's or an instance's name: DUT/MFP, DUT/XC, \
     DUT/XC/MFP";

/// Which devices of a Monte Carlo sample draw mismatch: those at or under
/// `only`'s paths, every device but those at or under `without`'s, or none.
/// A path is at or under another where it is the other, or the other
/// followed by [`INSIDE`] begins it. Made only of paths whose syntax and
/// order it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MismatchMask(Selection);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Selection {
    Only(Vec<String>),
    Without(Vec<String>),
    None,
}

impl MismatchMask {
    /// The mask of only the devices at or under `paths`.
    ///
    /// # Errors
    ///
    /// As [`MismatchMask::from_proto`]'s of its paths.
    pub fn only<I, S>(paths: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let paths: Vec<String> = paths.into_iter().map(Into::into).collect();
        Ok(Self(Selection::Only(read_paths("only", &paths)?)))
    }

    /// The mask of every device but those at or under `paths`.
    ///
    /// # Errors
    ///
    /// As [`MismatchMask::from_proto`]'s of its paths.
    pub fn without<I, S>(paths: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let paths: Vec<String> = paths.into_iter().map(Into::into).collect();
        Ok(Self(Selection::Without(read_paths("without", &paths)?)))
    }

    /// The mask in which no device draws.
    pub fn none() -> Self {
        Self(Selection::None)
    }

    /// `message` read, its paths' syntax and order held.
    ///
    /// # Errors
    ///
    /// A mask of no kind, `none` false, a list of no path, a path that is no
    /// reference of an instance's or a device's name (a connection's form, a
    /// group's, a net's name of brackets, or a text of no form), and a list
    /// out of order, of a path twice or of a path under another.
    pub fn from_proto(message: &compile::MismatchMask) -> Result<Self, String> {
        match &message.kind {
            Some(compile::mismatch_mask::Kind::Only(list)) => {
                Self::only(list.paths.iter().cloned())
            }
            Some(compile::mismatch_mask::Kind::Without(list)) => {
                Self::without(list.paths.iter().cloned())
            }
            Some(compile::mismatch_mask::Kind::None(true)) => Ok(Self::none()),
            Some(compile::mismatch_mask::Kind::None(false)) => {
                Err("a mismatch mask's none is true where it is set".to_string())
            }
            None => Err("a mismatch mask states none of only, without and none".to_string()),
        }
    }

    /// Its keyword: `only`, `without` or `none`.
    pub fn word(&self) -> &'static str {
        match &self.0 {
            Selection::Only(_) => "only",
            Selection::Without(_) => "without",
            Selection::None => "none",
        }
    }

    /// Its paths, none of `none`.
    pub fn paths(&self) -> &[String] {
        match &self.0 {
            Selection::Only(paths) | Selection::Without(paths) => paths,
            Selection::None => &[],
        }
    }

    /// Whether it is `only`'s, which must select a device that varies.
    pub fn is_only(&self) -> bool {
        matches!(self.0, Selection::Only(_))
    }

    /// Whether the device at `device`, its path from the testbench
    /// (`DUT/X1/M1`), draws.
    pub fn selects(&self, device: &str) -> bool {
        match &self.0 {
            Selection::Only(paths) => paths.iter().any(|path| at_or_under(device, path)),
            Selection::Without(paths) => !paths.iter().any(|path| at_or_under(device, path)),
            Selection::None => false,
        }
    }
}

/// Whether `device` is `path` or under it.
fn at_or_under(device: &str, path: &str) -> bool {
    device
        .strip_prefix(path)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(INSIDE))
}

/// `paths`, the list of `word`, each a reference of an instance's or a
/// device's name, at least one, strictly sorted and none under another.
fn read_paths(word: &str, paths: &[String]) -> Result<Vec<String>, String> {
    if paths.is_empty() {
        return Err(match word {
            "only" => "a mismatch mask's only lists no path: a sample in which no device draws \
                       is none"
                .to_string(),
            _ => "a mismatch mask's without lists no path: a sample in which every device draws \
                  has no mask"
                .to_string(),
        });
    }
    for path in paths {
        syntax(path)?;
    }
    for pair in paths.windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        if before == after {
            return Err(format!(
                "a mismatch mask's {word} lists {} twice",
                quoted(after)
            ));
        }
        if before > after {
            return Err(format!(
                "a mismatch mask's {word} lists {} after {}: its paths are sorted",
                quoted(after),
                quoted(before)
            ));
        }
    }
    let listed: HashSet<&str> = paths.iter().map(String::as_str).collect();
    for path in paths {
        for (at, _) in path.match_indices(INSIDE) {
            let outer = &path[..at];
            if listed.contains(outer) {
                return Err(format!(
                    "a mismatch mask's {word} lists {} and {}, which is under it",
                    quoted(outer),
                    quoted(path)
                ));
            }
        }
    }
    Ok(paths.to_vec())
}

/// Refuses `path` unless it is a reference (`circuit_references`) whose
/// leaf is a device's or an instance's name.
fn syntax(path: &str) -> Result<(), String> {
    match Reference::parse(path) {
        Err(refusal) => Err(format!("a mismatch mask's path {refusal}")),
        Ok((_, Leaf::Identifier(name))) if is_name(name) => Ok(()),
        Ok((_, Leaf::Identifier(name))) => Err(format!(
            "{} ends in a net's name, {name}, which is no device's or instance's: {PATH_FORM}",
            quoted(path)
        )),
        Ok((_, Leaf::Connection(connection))) => Err(format!(
            "{} has a connection's form, {connection}, which names a terminal or a port, not a device or an instance: \
             {PATH_FORM}",
            quoted(path)
        )),
        Ok((_, Leaf::Group(members))) => Err(format!(
            "{} is a group's form, {}, whose members a mismatch mask lists as paths of their \
             own: {PATH_FORM}",
            quoted(path),
            members.join("+")
        )),
    }
}

/// Refuses `mask` on `fixture` where a path names no instance or device of
/// its testbench, and where `only` or `without` splits a pool of an
/// extracted block's passives or diodes of several devices at a placement
/// of its module (`Annotated.pools`). A module of cards's paths are those of
/// its source schematic (`Annotated.schematic`), or, of one that carries
/// none, those of its units' devices; a module of cards that carries no
/// pools has none to split. `fixture` is the caller's, before a drive, a
/// break or a meter edits it: a source that a break or a meter adds to the
/// testbench is the compiler's, which no mask names.
///
/// # Errors
///
/// The path that names nothing, or the pool that the mask splits.
pub fn check(mask: &MismatchMask, fixture: &ExtractedFixture) -> Result<(), String> {
    let testbench = &fixture.testbench;
    let modules: HashMap<&str, &Module> = testbench
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let top = modules
        .get(testbench.top.as_str())
        .copied()
        .ok_or_else(|| format!("the testbench has no module {}", quoted(&testbench.top)))?;
    for path in mask.paths() {
        let parts: Vec<&str> = path.split(INSIDE).collect();
        found(path, &parts, 0, top, &modules, Some(fixture))?;
    }
    if mask.paths().is_empty() {
        return Ok(());
    }
    let mut placed: Vec<String> = Vec::new();
    pools(mask, fixture, top, "", &modules, &mut placed)
}

/// Refuses `path` unless its parts from `at` name an instance or a device
/// of `module`, a module of netlists of the testbench, or of a source
/// schematic where `fixture` is none.
fn found(
    path: &str,
    parts: &[&str],
    at: usize,
    module: &Module,
    modules: &HashMap<&str, &Module>,
    fixture: Option<&ExtractedFixture>,
) -> Result<(), String> {
    let part = parts[at];
    let last = at + 1 == parts.len();
    let within = if at == 0 {
        "the testbench".to_string()
    } else {
        parts[..at].join("/")
    };
    let nothing = || {
        format!(
            "a mismatch mask's path {} names no instance or device of the testbench: {within} \
             has none named {part}",
            quoted(path)
        )
    };
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Err(nothing());
    };
    if let Some(instance) = netlist.instances.iter().find(|i| i.name == part) {
        if last {
            return Ok(());
        }
        let Some(&child) = modules.get(instance.module.as_str()) else {
            return Err(format!(
                "a mismatch mask's path {}: {} places {}, which the circuit lacks",
                quoted(path),
                parts[..=at].join("/"),
                quoted(&instance.module)
            ));
        };
        return match (&child.body, fixture) {
            (Some(module::Body::Cards(_)), Some(fixture)) => {
                match fixture.schematics.get(&child.name) {
                    Some(schematic) => {
                        let inner: HashMap<&str, &Module> = schematic
                            .modules
                            .iter()
                            .map(|m| (m.name.as_str(), m))
                            .collect();
                        let top = inner.get(schematic.top.as_str()).copied().ok_or_else(|| {
                            format!(
                                "{}'s source schematic has no module {}",
                                child.name,
                                quoted(&schematic.top)
                            )
                        })?;
                        found(path, parts, at + 1, top, &inner, None)
                    }
                    None => unit_of(
                        path,
                        parts,
                        at + 1,
                        fixture.units.get(&child.name).map_or(&[], Vec::as_slice),
                    ),
                }
            }
            _ => found(path, parts, at + 1, child, modules, fixture),
        };
    }
    if netlist.devices.iter().any(|d| d.name == part) {
        if last {
            return Ok(());
        }
        return Err(format!(
            "a mismatch mask's path {} names no instance or device of the testbench: {} is a \
             device, which holds none",
            quoted(path),
            parts[..=at].join("/")
        ));
    }
    Err(nothing())
}

/// Refuses `path` unless its parts from `at` name a device of `units`, a
/// module of cards' units, or an instance that holds one.
fn unit_of(path: &str, parts: &[&str], at: usize, units: &[Unit]) -> Result<(), String> {
    let inner = parts[at..].join("/");
    let held = units.iter().any(|unit| at_or_under(&unit.device, &inner));
    if held {
        Ok(())
    } else {
        Err(format!(
            "a mismatch mask's path {} names no device of {}'s units, of which a block \
             extracted from its layout without its source schematic gives its devices",
            quoted(path),
            parts[..at].join("/")
        ))
    }
}

/// Refuses `mask` where it selects some of a pool's devices and not others,
/// at any placement of a module of cards under `module`, the module at the
/// testbench's path `prefix`; `placed` holds the instances from the
/// testbench down to it.
fn pools(
    mask: &MismatchMask,
    fixture: &ExtractedFixture,
    module: &Module,
    prefix: &str,
    modules: &HashMap<&str, &Module>,
    placed: &mut Vec<String>,
) -> Result<(), String> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Ok(());
    };
    for instance in &netlist.instances {
        let at = if prefix.is_empty() {
            instance.name.clone()
        } else {
            format!("{prefix}/{}", instance.name)
        };
        let Some(&child) = modules.get(instance.module.as_str()) else {
            continue;
        };
        if placed.contains(&child.name) {
            return Err(format!("{} places itself", quoted(&child.name)));
        }
        match &child.body {
            Some(module::Body::Netlist(_)) => {
                placed.push(child.name.clone());
                pools(mask, fixture, child, &at, modules, placed)?;
                placed.pop();
            }
            Some(module::Body::Cards(_)) => {
                for pool in fixture.pools.get(&child.name).into_iter().flatten() {
                    if pool.devices.len() < 2 {
                        continue;
                    }
                    let (taken, left): (Vec<String>, Vec<String>) = pool
                        .devices
                        .iter()
                        .map(|device| format!("{at}/{device}"))
                        .partition(|device| mask.selects(device));
                    if !taken.is_empty() && !left.is_empty() {
                        return Err(format!(
                            "a mismatch mask's {} splits {at}'s pool of {} ({}): it selects {} \
                             and not {}, whose cards dealing gives its devices in path order, \
                             not by their places; a mask takes a pool's devices whole",
                            mask.word(),
                            pool.devices.join(", "),
                            pool.key,
                            taken.join(", "),
                            left.join(", "),
                        ));
                    }
                }
            }
            None => {}
        }
    }
    Ok(())
}
