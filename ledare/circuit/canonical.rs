// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The canonical form and the content hashes of circuits: canonical.py.
//!
//! A canonical package has every unordered repeated field sorted, so that
//! two packages that describe the same circuit encode to the same bytes.
//! Order that carries meaning is kept: the order of a module's ports (the
//! `.subckt` card's) and of the points of a piecewise linear waveform.
//!
//! A module's name ends in its hash, so the canonical form is the Python's
//! byte for byte (proposals/done/procedural_schematics.md, "Byte for byte"): it
//! sorts as the Python sorts, stably; it clones a message where the Python
//! copies one, so that its unknown fields stay, and builds one from
//! `Default` where the Python builds one anew, so that they go.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use buffa::{EnumValue, Enumeration, Message};
use circuit_rust_proto::ledare::{
    Intent, MatchGroup, MirrorParasitics, Module, NetPair, Netlist, Package, intent, module,
};
use sha2::{Digest, Sha256};

use crate::electrical;
use crate::modules::{self, Modules};
use crate::{Missing, Unsupported};

/// How [`module_hash`] fails: a module that the package lacks, as
/// [`closure`] fails, or an input that no caller gives, as
/// [`canonicalize`] fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The module, or a module that it instantiates, that the package
    /// lacks.
    Missing(Missing),
    /// An input that no caller gives ([`canonicalize`]).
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

impl From<Unsupported> for Failure {
    fn from(unsupported: Unsupported) -> Failure {
        Failure::Unsupported(unsupported)
    }
}

/// A canonical copy of `package`: its modules sorted by name; each
/// netlist's nets sorted, its instances and devices by name, each
/// instance's connections by port; each symmetric and mirrored pair's two
/// names sorted; the matched groups of the same members merged into one,
/// its properties sorted and each once; each intent stated twice, of the
/// same encoding, kept once; the mirror parasitics of each module united
/// (`mirror_parasitics`, below); and each netlist's intents sorted by
/// their encodings.
///
/// A mirror parasitics declaration that names no property or a net that
/// its module lacks, or whose exclusions fail with an `ExclusionError`,
/// a `SymmetryError` or as a lookup fails, the three that the Python
/// catches, is kept as stated, so that validation finds it. Fails where
/// the exclusions fail with [`Unsupported`], as the symmetry does, which
/// the Python doesn't catch: on a device of no kind among the parts that
/// the symmetry reads, or a module that is its own mirror image within
/// itself.
pub fn canonicalize(package: &Package) -> Result<Package, Unsupported> {
    let mut result = package.clone();
    result.modules.sort_by(|a, b| a.name.cmp(&b.name));
    // Each module's mirror parasitics, by its name, in the order of the
    // names' first modules, which are sorted.
    let mut mirrors: BTreeMap<String, Vec<MirrorParasitics>> = BTreeMap::new();
    for module in &mut result.modules {
        let Some(module::Body::Netlist(netlist)) = &mut module.body else {
            continue;
        };
        netlist.nets.sort();
        netlist.instances.sort_by(|a, b| a.name.cmp(&b.name));
        for instance in &mut netlist.instances {
            instance.connections.sort_by(|a, b| a.port.cmp(&b.port));
        }
        netlist.devices.sort_by(|a, b| a.name.cmp(&b.name));
        // The Python's two dicts are iterated only into a list that is
        // then sorted by the intents' encodings, so their orders reach no
        // result: each is a `BTreeMap`.
        let mut groups: BTreeMap<Vec<String>, MatchGroup> = BTreeMap::new();
        let mut others: BTreeMap<Vec<u8>, Intent> = BTreeMap::new();
        for mut intent in std::mem::take(&mut netlist.intents) {
            match &mut intent.kind {
                Some(intent::Kind::Match(value))
                    if !value.geometry.is_empty() || !value.electrical.is_empty() =>
                {
                    let mut members = value.members.clone();
                    members.sort();
                    let group = groups
                        .entry(members)
                        .or_insert_with_key(|members| MatchGroup {
                            members: members.clone(),
                            ..Default::default()
                        });
                    group.geometry.extend_from_slice(&value.geometry);
                    group.electrical.extend_from_slice(&value.electrical);
                    continue;
                }
                Some(intent::Kind::MirrorParasitics(value)) => {
                    mirrors
                        .entry(module.name.clone())
                        .or_default()
                        .push((**value).clone());
                    continue;
                }
                Some(intent::Kind::Symmetry(pair)) => sort_pair(&mut pair.a, &mut pair.b),
                Some(intent::Kind::Mirrored(pair)) => sort_pair(&mut pair.a, &mut pair.b),
                Some(intent::Kind::DifferentialPair(pair)) => sort_pair(&mut pair.a, &mut pair.b),
                // A matched group of no property is kept as stated.
                Some(
                    intent::Kind::Match(_)
                    | intent::Kind::Sensitive(_)
                    | intent::Kind::Aggressor(_)
                    | intent::Kind::DummySwitch(_)
                    | intent::Kind::SpeedCritical(_)
                    | intent::Kind::ForwardBiased(_)
                    | intent::Kind::AgingCritical(_)
                    | intent::Kind::ResistanceCritical(_),
                )
                | None => {}
            }
            others.insert(intent.encode_to_vec(), intent);
        }
        let mut intents: Vec<Intent> = others.into_values().collect();
        for mut group in groups.into_values() {
            group.geometry = sorted_set(std::mem::take(&mut group.geometry));
            group.electrical = sorted_set(std::mem::take(&mut group.electrical));
            intents.push(Intent {
                kind: Some(intent::Kind::from(group)),
                ..Default::default()
            });
        }
        netlist.intents = sorted_by_encoding(intents);
    }
    // Structural declarations in every child must be normalized before
    // resolving an exclusion's mirror side, independently of module
    // ordering.
    for (name, values) in &mirrors {
        let united = mirror_parasitics(values, &Modules::of(&result), name)?;
        // The last module of the name, the one that the Python's dict of
        // the modules holds; a module of the name is there, as the name is
        // a module's.
        let Some(module) = result.modules.iter_mut().rev().find(|m| m.name == *name) else {
            continue;
        };
        // Where its body is another, the Python's writing into
        // `module.netlist` makes the netlist its body, which clears the
        // oneof's other field.
        let mut netlist = match module.body.take() {
            Some(module::Body::Netlist(netlist)) => netlist,
            Some(module::Body::Cards(_)) | None => Box::<Netlist>::default(),
        };
        let mut intents = std::mem::take(&mut netlist.intents);
        intents.extend(united);
        netlist.intents = sorted_by_encoding(intents);
        module.body = Some(module::Body::Netlist(netlist));
    }
    Ok(result)
}

/// The SHA-256 of the canonical encoding of `package`, in lower-case hex.
/// Fails as [`canonicalize`] fails.
pub fn content_hash(package: &Package) -> Result<String, Unsupported> {
    let encoded = canonicalize(package)?.encode_to_vec();
    Ok(Sha256::digest(&encoded)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// The package of module `name` of `package` and every module that it
/// instantiates, sorted by name, each the last module of its name; its top
/// is `name`. Fails with [`Missing`] where the package lacks one of them.
pub fn closure(package: &Package, name: &str) -> Result<Package, Missing> {
    let modules = Modules::of(package);
    let mut needed: BTreeMap<&str, &Module> = BTreeMap::new();
    let mut pending = vec![name];
    while let Some(current) = pending.pop() {
        if needed.contains_key(current) {
            continue;
        }
        let module = modules.named(current)?;
        needed.insert(current, module);
        pending.extend(
            modules::instances(module)
                .iter()
                .map(|instance| instance.module.as_str()),
        );
    }
    Ok(Package {
        modules: needed.into_values().cloned().collect(),
        top: name.to_string(),
        ..Default::default()
    })
}

/// The content hash of module `name` of `package` and everything that it
/// instantiates ([`closure`]). The module's own name is not part of the
/// hash, so the hash can name the module: two modules of equal hashes are
/// interchangeable wherever they are used. Fails as [`closure`] and
/// [`canonicalize`] fail.
pub fn module_hash(package: &Package, name: &str) -> Result<String, Failure> {
    let mut result = closure(package, name)?;
    result.top.clear();
    for module in &mut result.modules {
        if module.name == name {
            module.name.clear();
        }
    }
    Ok(content_hash(&result)?)
}

/// A property of a mirror parasitics declaration, in the order in which
/// the Python reads them.
#[derive(Clone, Copy)]
enum Property {
    Capacitance,
    Resistance,
}

/// A declaration's part in its property's union: the nets that it selects,
/// or `None` for every net, and its capacitance exclusions, the resolved
/// comparisons and the nets on both of their sides
/// ([`electrical::exclusions`]), which a resistance has none of.
type Contribution = (
    Option<BTreeSet<String>>,
    BTreeMap<electrical::NetPair, BTreeSet<String>>,
);

/// The mirror parasitics declarations `values` of module `name`, united:
/// for each property, one declaration whose scope is all nets where one of
/// its declarations selects all, and else every net that they select, and
/// which keeps only the exclusions that no declaration of the property
/// that covers the comparison leaves out; a capacitance and a resistance
/// of the same scope and exclusions in one declaration. Each declaration
/// that can't be resolved is kept as stated, once, in an `Intent` built
/// anew around it ([`canonicalize`]).
///
/// The Python's dicts are iterated into a list that its caller sorts by
/// the intents' encodings, so their orders reach no result: each is a
/// `BTreeMap`, of which a key given again keeps the last value, as a
/// dict's does.
fn mirror_parasitics(
    values: &[MirrorParasitics],
    modules: &Modules,
    name: &str,
) -> Result<Vec<Intent>, Unsupported> {
    let nets: BTreeSet<&str> = modules
        .get(name)
        .map(modules::nets)
        .unwrap_or_default()
        .iter()
        .map(String::as_str)
        .collect();
    let mut invalid: BTreeMap<Vec<u8>, Intent> = BTreeMap::new();
    let mut capacitances: Vec<Contribution> = Vec::new();
    let mut resistances: Vec<Contribution> = Vec::new();
    for value in values {
        let intent = Intent {
            kind: Some(intent::Kind::from(value.clone())),
            ..Default::default()
        };
        // Invalid declarations must survive even beside unrestricted
        // equality.
        if (!value.capacitance && !value.resistance)
            || value.nets.iter().any(|net| !nets.contains(net.as_str()))
        {
            invalid.insert(intent.encode_to_vec(), intent);
            continue;
        }
        let excluded = match electrical::exclusions(value, modules, name) {
            Ok(excluded) => excluded,
            Err(
                electrical::Failure::Exclusion(_)
                | electrical::Failure::Symmetry(_)
                | electrical::Failure::Missing(_),
            ) => {
                invalid.insert(intent.encode_to_vec(), intent);
                continue;
            }
            Err(electrical::Failure::Unsupported(unsupported)) => return Err(unsupported),
        };
        let selected = (!value.nets.is_empty()).then(|| value.nets.iter().cloned().collect());
        if value.capacitance {
            capacitances.push((selected.clone(), excluded));
        }
        if value.resistance {
            resistances.push((selected, BTreeMap::new()));
        }
    }
    let mut combined: BTreeMap<(Vec<String>, Vec<electrical::NetPair>), MirrorParasitics> =
        BTreeMap::new();
    for (property, contributions) in [
        (Property::Capacitance, &capacitances),
        (Property::Resistance, &resistances),
    ] {
        // The Python's dict has a property only where a declaration has it.
        if contributions.is_empty() {
            continue;
        }
        let scope: Vec<String> = if contributions.iter().any(|(nets, _)| nets.is_none()) {
            Vec::new()
        } else {
            contributions
                .iter()
                .flat_map(|(nets, _)| nets.iter().flatten())
                .cloned()
                .collect::<BTreeSet<String>>()
                .into_iter()
                .collect()
        };
        let mut candidates: BTreeMap<&electrical::NetPair, &BTreeSet<String>> = BTreeMap::new();
        for (_, excluded) in contributions {
            for (pair, nets) in excluded {
                candidates.insert(pair, nets);
            }
        }
        let excluded: Vec<electrical::NetPair> = candidates
            .into_iter()
            .filter(|(pair, nets)| {
                !contributions.iter().any(|(selected, exceptions)| {
                    selected
                        .as_ref()
                        .is_none_or(|selected| !nets.is_disjoint(selected))
                        && !exceptions.contains_key(*pair)
                })
            })
            .map(|(pair, _)| pair.clone())
            .collect();
        let value = combined
            .entry((scope, excluded))
            .or_insert_with_key(|(scope, excluded)| MirrorParasitics {
                nets: scope.clone(),
                exclude_capacitances: excluded
                    .iter()
                    .map(|(a, b)| NetPair {
                        a: a.clone(),
                        b: b.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            });
        match property {
            Property::Capacitance => value.capacitance = true,
            Property::Resistance => value.resistance = true,
        }
    }
    Ok(invalid
        .into_values()
        .chain(combined.into_values().map(|value| Intent {
            kind: Some(intent::Kind::from(value)),
            ..Default::default()
        }))
        .collect())
}

/// Sorts a pair's two names, `pair.a, pair.b = sorted((pair.a, pair.b))`.
fn sort_pair(a: &mut String, b: &mut String) {
    if *b < *a {
        std::mem::swap(a, b);
    }
}

/// `sorted(set(values))`: each value once, by its number, an unknown one's
/// too.
fn sorted_set<E: Enumeration>(values: Vec<EnumValue<E>>) -> Vec<EnumValue<E>> {
    let by_number: BTreeMap<i32, EnumValue<E>> = values
        .into_iter()
        .map(|value| (value.to_i32(), value))
        .collect();
    by_number.into_values().collect()
}

/// `intents` sorted by their encodings, stably, as Python sorts them by
/// `SerializeToString(deterministic=True)`.
fn sorted_by_encoding(intents: Vec<Intent>) -> Vec<Intent> {
    let mut keyed: Vec<(Vec<u8>, Intent)> = intents
        .into_iter()
        .map(|intent| (intent.encode_to_vec(), intent))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, intent)| intent).collect()
}

#[cfg(test)]
#[path = "canonical_tests.rs"]
mod tests;
