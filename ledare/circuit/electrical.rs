// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Scopes and local exceptions of explicit mirror electrical intents:
//! electrical.py's `exclusion_errors` and `exclusions`, which the canonical
//! form and validation call, and `covers`, which the procedural layouts'
//! host reads of a pair of matched nets (`matched_nets`, as
//! routing/assistance.py's `MatchedNets` reads it).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use circuit_rust_proto::ledare::MirrorParasitics;
use ledare_literals::quoted;

use crate::modules::{self, Modules};
use crate::symmetry;
use crate::{Missing, Unsupported};

/// How [`exclusions`] fails: Python's `ExclusionError` or `SymmetryError`,
/// in its words, a `KeyError` of a lookup, or a `ValueError` of an input
/// that no caller gives (proposals/done/procedural_schematics.md, "Where the
/// Python raises").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `ExclusionError`: a named capacitance exclusion cannot identify a
    /// selected comparison.
    Exclusion(String),
    /// `SymmetryError`, of the module's symmetry ([`symmetry::partial`]).
    Symmetry(String),
    /// A module, a part or a terminal that the package lacks.
    Missing(Missing),
    /// An input that no caller gives ([`symmetry::Failure::Unsupported`]).
    Unsupported(Unsupported),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Exclusion(words) | Failure::Symmetry(words) => f.write_str(words),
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

impl From<symmetry::Failure> for Failure {
    fn from(failure: symmetry::Failure) -> Failure {
        match failure {
            symmetry::Failure::Symmetry(words) => Failure::Symmetry(words),
            symmetry::Failure::Missing(missing) => Failure::Missing(missing),
            symmetry::Failure::Unsupported(unsupported) => Failure::Unsupported(unsupported),
        }
    }
}

/// A pair of nets, `NetPair`: the two of an excluded comparison's side.
pub type NetPair = (String, String);

/// The checks of `value` that need no valid structural mirror mapping: its
/// exclusions against capacitance and `nets`, the module's, in the order
/// found.
pub fn exclusion_errors(value: &MirrorParasitics, nets: &[String]) -> Vec<String> {
    let mut errors = Vec::new();
    if !value.exclude_capacitances.is_empty() && !value.capacitance {
        errors.push("capacitance exclusions need capacitance enabled".to_string());
    }
    for pair in &value.exclude_capacitances {
        for net in [&pair.a, &pair.b] {
            if !nets.contains(net) {
                errors.push(format!(
                    "capacitance exclusion refers to unknown net {}",
                    quoted(net)
                ));
            }
        }
        if pair.a == pair.b {
            errors.push("capacitance exclusion needs two distinct nets".to_string());
        }
    }
    errors
}

/// The kinds of comparison that a mirror parasitics declaration selects,
/// as electrical.py's `covers` names them by its fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    /// Its `capacitance`.
    Capacitance,
    /// Its `resistance`.
    Resistance,
}

/// Whether `value` requires the comparison of `kind` between the nets of
/// `pair` and those of `image`, each a pair of nets: where it selects that
/// kind, its `nets` are empty or name a net of either, and, for a
/// capacitance, no exclusion of its is either pair (electrical.py's
/// `covers`).
pub fn covers(
    value: &MirrorParasitics,
    kind: Comparison,
    pair: [&str; 2],
    image: [&str; 2],
) -> bool {
    let selected = match kind {
        Comparison::Capacitance => value.capacitance,
        Comparison::Resistance => value.resistance,
    };
    if !selected {
        return false;
    }
    if !value.nets.is_empty()
        && !value
            .nets
            .iter()
            .any(|net| pair.contains(&net.as_str()) || image.contains(&net.as_str()))
    {
        return false;
    }
    // Two pairs as sets, as Python's frozensets compare them.
    let same = |excluded: [&str; 2], other: [&str; 2]| {
        let mut a = excluded;
        let mut b = other;
        a.sort_unstable();
        b.sort_unstable();
        a == b
    };
    kind != Comparison::Capacitance
        || !value.exclude_capacitances.iter().any(|excluded| {
            let excluded = [excluded.a.as_str(), excluded.b.as_str()];
            same(excluded, pair) || same(excluded, image)
        })
}

/// The canonical excluded pairs of `value`, a declaration of module `name`
/// (one of `modules`), and all nets on both sides of each comparison. It
/// uses the same partial map, with the symmetric one where a pair has no
/// image in it, as the layout's check. The lexicographically first of the
/// two pairs names a comparison. Fails with [`Failure::Exclusion`] where
/// [`exclusion_errors`] finds any, joined, or an exclusion has no mirror
/// comparison, is its own mirror image or is outside the selected nets,
/// and as the symmetry fails.
pub fn exclusions(
    value: &MirrorParasitics,
    modules: &Modules,
    name: &str,
) -> Result<BTreeMap<NetPair, BTreeSet<String>>, Failure> {
    let module = modules.named(name)?;
    let errors = exclusion_errors(value, modules::nets(module));
    if !errors.is_empty() {
        return Err(Failure::Exclusion(errors.join("; ")));
    }
    if value.exclude_capacitances.is_empty() {
        return Ok(BTreeMap::new());
    }
    let partial = symmetry::partial(modules, name)?;
    let fallback = if symmetry::pairs(module)?.is_empty() {
        symmetry::Map::new()
    } else {
        symmetry::mirror(modules, name)?
    };
    let mut found = BTreeMap::new();
    for pair in &value.exclude_capacitances {
        let mapping = if partial.contains_key(&pair.a) && partial.contains_key(&pair.b) {
            &partial
        } else {
            &fallback
        };
        if !mapping.contains_key(&pair.a) || !mapping.contains_key(&pair.b) {
            return Err(Failure::Exclusion(format!(
                "capacitance exclusion {}, {} has no mirror comparison",
                quoted(&pair.a),
                quoted(&pair.b)
            )));
        }
        let (a, b) = sorted(&pair.a, &pair.b);
        let images = (mapping.get(a), mapping.get(b));
        let (Some(image_a), Some(image_b)) = images else {
            return Err(Failure::Missing(Missing(format!(
                "the mirror image of {} or {}",
                quoted(a),
                quoted(b)
            ))));
        };
        let (c, d) = sorted(image_a, image_b);
        if (a, b) == (c, d) {
            return Err(Failure::Exclusion(format!(
                "capacitance exclusion {}, {} is its own mirror image",
                quoted(a),
                quoted(b)
            )));
        }
        let nets: BTreeSet<String> = [a, b, c, d].into_iter().map(str::to_string).collect();
        if !value.nets.is_empty() && !value.nets.iter().any(|net| nets.contains(net)) {
            return Err(Failure::Exclusion(format!(
                "capacitance exclusion {}, {} is outside the selected nets",
                quoted(a),
                quoted(b)
            )));
        }
        let (first, second) = (a, b).min((c, d));
        found.insert((first.to_string(), second.to_string()), nets);
    }
    Ok(found)
}

/// The two names in order, `sorted((a, b))`.
fn sorted<'n>(a: &'n str, b: &'n str) -> (&'n str, &'n str) {
    if b < a { (b, a) } else { (a, b) }
}

#[cfg(test)]
#[path = "electrical_tests.rs"]
mod tests;
