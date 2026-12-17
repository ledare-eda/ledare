// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which cells blocks' own matching tests check, by the targets that draw
//! them: each target's tested index (matching_index.proto), which its
//! `<name>_<pdk>_matching_index` action writes (`index`, matching_index.rs),
//! and the graph of targets that a matching report reads of its own index
//! and those of the targets below it (`Scope`; decisions/signoff.md, "A
//! matching report knows which cells blocks' own tests check from a tested
//! index of each target, ...").
//!
//! An index names its target, its process, the top of the cells that the
//! target's layout action drew there (none without a layout) and the
//! target's effective direct children, by their repository-qualified
//! labels. Given together, the indices of a hierarchy are its graph: a
//! target's children are its own and no other target's, so a layoutless
//! target forwards the drawn targets below it without making them its
//! parent's children, and two targets that draw alike stay two. Each
//! target's coverage is a digest of what it is, what it drew and its
//! children's coverages (`Scope::coverage`), which changes where any
//! target below it changes, or where one is placed by another path. Its
//! equivalence (`Scope::equivalence`) is the same digest without the labels
//! and of its drawn children alone, the cells that its own report can take
//! for its children's: two targets that draw alike and are equivalent are
//! measured alike, which a parent that places their cell relies on.

use std::collections::HashMap;

use matching_index_rust_proto::ledare::{MatchingIndex, MatchingIndexCell};
use sha2::{Digest, Sha256};

#[cfg(test)]
#[path = "matching_scope_tests.rs"]
mod tests;

/// The format of the indices that `index` writes and `Scope::of` reads.
pub const FORMAT: u32 = 1;

/// A cell that a target drew: the top of its cells, by its name and its
/// fingerprint (cell_fingerprint.rs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub name: String,
    pub fingerprint: String,
}

/// A target of an index: its label, the cell that it drew, if any, and its
/// effective direct children's labels, each once, sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub label: String,
    pub cell: Option<Drawn>,
    pub children: Vec<String>,
}

/// An index that a report is given, decoded, with where it came from, as
/// the report's refusals name it (a path).
#[derive(Clone, Debug)]
pub struct Given {
    pub source: String,
    pub index: MatchingIndex,
}

/// The index of `target` on `pdk`, which drew `cell` there, if it has a
/// layout, of `children`, its effective direct children's labels, which it
/// keeps each once, sorted, as two fields can name one target.
pub fn index(target: &str, pdk: &str, cell: Option<Drawn>, children: &[String]) -> MatchingIndex {
    let mut children = children.to_vec();
    children.sort();
    children.dedup();
    MatchingIndex {
        format: FORMAT,
        target: target.to_string(),
        pdk: pdk.to_string(),
        cell: match cell {
            Some(drawn) => buffa::MessageField::some(MatchingIndexCell {
                name: drawn.name,
                fingerprint: drawn.fingerprint,
                ..Default::default()
            }),
            None => buffa::MessageField::none(),
        },
        children,
        ..Default::default()
    }
}

/// The target of `given`, an index on `pdk`, or why it is none: an index
/// of another format, as a file that is no index decodes, of no target, on
/// another process, of a cell without its name or fingerprint, or whose
/// children aren't labels each once, sorted, nor its own.
fn target(pdk: &str, given: &Given) -> Result<Target, String> {
    let (source, index) = (&given.source, &given.index);
    if index.format != FORMAT {
        return Err(format!(
            "{source} is no matching index of format {FORMAT}: its format is {}",
            index.format
        ));
    }
    let label = &index.target;
    if label.is_empty() {
        return Err(format!("{source} is a matching index of no target"));
    }
    if index.pdk != pdk {
        return Err(format!(
            "{source} is {label}'s matching index on {}, not on {pdk}",
            index.pdk
        ));
    }
    let cell = match index.cell.as_option() {
        None => None,
        Some(cell) if cell.name.is_empty() || cell.fingerprint.is_empty() => {
            return Err(format!(
                "{source} gives {label}'s cell without its name or its fingerprint"
            ));
        }
        Some(cell) => Some(Drawn {
            name: cell.name.clone(),
            fingerprint: cell.fingerprint.clone(),
        }),
    };
    let sorted = index.children.windows(2).all(|pair| pair[0] < pair[1]);
    if !sorted || index.children.iter().any(|c| c.is_empty() || c == label) {
        return Err(format!(
            "{source} lists {label}'s children other than by their labels, each once, \
             sorted, and none its own"
        ));
    }
    Ok(Target {
        label: label.clone(),
        cell,
        children: index.children.clone(),
    })
}

/// A report's root and the targets below it, of their indices: the root
/// first, then each target that it reaches, once, depth first in its
/// children's labels' order; and each one's coverage.
#[derive(Debug)]
pub struct Scope {
    targets: Vec<Target>,
    at: HashMap<String, usize>,
    coverage: Vec<String>,
    equivalence: Vec<String>,
}

impl Scope {
    /// The scope of `root`, the report's own index, on `pdk`, resolved
    /// through `tested`, those of the targets below it, or why it is none:
    /// an index that `target` refuses; two of one target that disagree; a
    /// target that the root reaches whose index isn't given; or a target
    /// below itself. Indices that the root doesn't reach are read and
    /// otherwise left out, as they cover nothing of it.
    pub fn of(pdk: &str, root: &Given, tested: &[Given]) -> Result<Scope, String> {
        let mut found: HashMap<String, (Target, &str)> = HashMap::new();
        let first = target(pdk, root)?;
        let label = first.label.clone();
        found.insert(label.clone(), (first, &root.source));
        for given in tested {
            let next = target(pdk, given)?;
            match found.get(&next.label) {
                Some((known, _)) if *known == next => {}
                Some((_, source)) => {
                    return Err(format!(
                        "{source} and {} are two matching indices of {} that disagree",
                        given.source, next.label
                    ));
                }
                None => {
                    found.insert(next.label.clone(), (next, &given.source));
                }
            }
        }
        // Depth first from the root, each target once, refusing a target
        // that is below itself; `order` gives each target where it is
        // first met, `done` the targets in the order that their children
        // are done, for their coverages.
        let mut order: Vec<String> = Vec::new();
        let mut done: Vec<String> = Vec::new();
        let mut state: HashMap<String, bool> = HashMap::new();
        let mut stack: Vec<(String, usize)> = vec![(label.clone(), 0)];
        state.insert(label.clone(), false);
        order.push(label);
        while let Some((at, next)) = stack.pop() {
            let children = &found[&at].0.children;
            let Some(child) = children.get(next) else {
                state.insert(at.clone(), true);
                done.push(at);
                continue;
            };
            stack.push((at.clone(), next + 1));
            match state.get(child) {
                Some(true) => {}
                Some(false) => {
                    return Err(format!("{child} is below itself in the matching indices"));
                }
                None if !found.contains_key(child) => {
                    return Err(format!(
                        "{at} has the child {child}, of which no matching index is given"
                    ));
                }
                None => {
                    state.insert(child.clone(), false);
                    order.push(child.clone());
                    stack.push((child.clone(), 0));
                }
            }
        }
        let at: HashMap<String, usize> = (order.iter().enumerate())
            .map(|(k, label)| (label.clone(), k))
            .collect();
        let mut coverage: Vec<String> = vec![String::new(); order.len()];
        let mut equivalence: Vec<String> = vec![String::new(); order.len()];
        for label in &done {
            let target = &found[label].0;
            let children: Vec<(&str, &str)> = (target.children.iter())
                .map(|child| (child.as_str(), coverage[at[child]].as_str()))
                .collect();
            coverage[at[label]] = covered(pdk, target, &children);
            let mut drawn: Vec<&str> = (target.children.iter())
                .filter(|child| found[*child].0.cell.is_some())
                .map(|child| equivalence[at[child]].as_str())
                .collect();
            drawn.sort();
            equivalence[at[label]] = equivalent(pdk, target, &drawn);
        }
        let targets = (order.iter()).map(|label| found[label].0.clone()).collect();
        Ok(Scope {
            targets,
            at,
            coverage,
            equivalence,
        })
    }

    /// The report's own target.
    pub fn root(&self) -> &Target {
        &self.targets[0]
    }

    /// The target of `label` that the root reaches, the root among them.
    pub fn target(&self, label: &str) -> Option<&Target> {
        self.at.get(label).map(|&k| &self.targets[k])
    }

    /// The effective direct children of `of`, a target of the scope, in
    /// their labels' order.
    pub fn children<'a>(&'a self, of: &'a Target) -> impl Iterator<Item = &'a Target> + 'a {
        (of.children.iter()).map(|child| &self.targets[self.at[child]])
    }

    /// The targets below the root, at any depth, each once.
    pub fn below(&self) -> impl Iterator<Item = &Target> {
        self.targets[1..].iter()
    }

    /// The coverage of the target of `label` that the root reaches, a
    /// SHA-256 digest in lowercase hex: of the index's format, the
    /// process, the target's label and drawn cell, and each child's label
    /// and coverage, in their labels' order.
    pub fn coverage(&self, label: &str) -> Option<&str> {
        self.at.get(label).map(|&k| self.coverage[k].as_str())
    }

    /// The equivalence of the target of `label` that the root reaches, a
    /// SHA-256 digest in lowercase hex: of the index's format, the process,
    /// the target's drawn cell and the equivalences of its children that
    /// have a layout, sorted, each as often as it is a child. No label is
    /// in it, nor a child without a layout, whose cell no report can take
    /// for its parent's child's (a target without a layout forwards the
    /// targets below it to the untested check alone): so two targets that
    /// draw alike and whose children below them draw alike, by the same
    /// paths through children with layouts, are measured alike by their own
    /// reports, as their reports take the same placed cells for their
    /// children's.
    pub fn equivalence(&self, label: &str) -> Option<&str> {
        self.at.get(label).map(|&k| self.equivalence[k].as_str())
    }
}

/// A SHA-256 digest of texts, each with its length before it, so that no
/// two targets' fields run into the same bytes, of `kind`, the index's
/// format, the process and `target`'s drawn cell first.
struct Digested(Sha256);

impl Digested {
    fn of(kind: &str, pdk: &str, target: &Target, label: bool) -> Digested {
        let mut digested = Digested(Sha256::new());
        digested.text(kind);
        digested.text(&FORMAT.to_string());
        digested.text(pdk);
        if label {
            digested.text(&target.label);
        }
        match &target.cell {
            None => digested.text(""),
            Some(cell) => {
                digested.text("drawn");
                digested.text(&cell.name);
                digested.text(&cell.fingerprint);
            }
        }
        digested
    }

    fn text(&mut self, words: &str) {
        self.0.update((words.len() as u64).to_le_bytes());
        self.0.update(words.as_bytes());
    }

    fn hex(self) -> String {
        (self.0.finalize().iter())
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

/// The coverage of `target` on `pdk`, of `children`, its children's labels
/// with their coverages.
fn covered(pdk: &str, target: &Target, children: &[(&str, &str)]) -> String {
    let mut digested = Digested::of("ledare.matching.coverage", pdk, target, true);
    digested.text(&children.len().to_string());
    for (label, coverage) in children {
        digested.text(label);
        digested.text(coverage);
    }
    digested.hex()
}

/// The equivalence of `target` on `pdk`, of `drawn`, the equivalences of
/// its children with a layout, sorted.
fn equivalent(pdk: &str, target: &Target, drawn: &[&str]) -> String {
    let mut digested = Digested::of("ledare.matching.equivalence", pdk, target, false);
    digested.text(&drawn.len().to_string());
    for equivalence in drawn {
        digested.text(equivalence);
    }
    digested.hex()
}
