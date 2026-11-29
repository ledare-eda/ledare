// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What in a GDS file the tools that read one would refuse, which
//! `gds_check` prints. Reading refuses what breaks the format's grammar
//! (`records`): a record of a type that the format hasn't, of another data
//! type or payload's length than its type has, out of its place or repeated
//! where it comes once, a FORMAT whose MASKs don't match it, a label, a
//! reference, a box or a node with another count of points than its kind
//! has. The check then holds what was read: a reference to a structure that
//! the file hasn't, a structure that places itself, directly or through
//! others, two structures of one name or one without a name, a boundary not
//! closed or of fewer than four points, a box not closed, a path of fewer
//! than two points, a path type that the format hasn't, units,
//! magnifications and arrays' counts that aren't positive, and a property
//! or a label past the format's limits. It doesn't look at the shapes'
//! geometry beyond their points' count and closure, which is DRC's.
//!
//! What it accepts on purpose: a polygon past one XY record, which gdstk
//! writes for Ledare and KLayout reads; a layer or a datatype of 256 to
//! 65,535, which KLayout and gdstk read; and a name of any length.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::records::options_problem;
use crate::{Element, ElementKind, Library, Point, Real, Units};

/// Something in a file that the tools would refuse.
#[derive(Debug, Clone, PartialEq)]
pub enum FileProblem {
    /// The bytes aren't a GDS file as the format gives it, as reading says,
    /// naming the record and its offset.
    Unreadable(String),
    /// A library header's optional record that the format doesn't allow
    /// where it stands, or of another data type or length than its type
    /// has, which reading refuses in a file and a library made otherwise
    /// may hold.
    HeaderRecords(String),
    /// The units aren't both positive.
    Units(Units),
    /// A structure without a name.
    Unnamed { index: usize },
    /// Two structures, or more, of one name, which a reference can't tell
    /// apart.
    Duplicate { name: String, count: usize },
    /// Structures that place themselves, directly or through one another,
    /// in the file's order, which no tool can flatten.
    Recursive { structures: Vec<String> },
    /// An element of `structure`, its index there, and what is wrong with
    /// it.
    Element {
        structure: String,
        element: usize,
        record: &'static str,
        problem: ElementProblem,
    },
}

/// What is wrong with an element.
#[derive(Debug, Clone, PartialEq)]
pub enum ElementProblem {
    /// It names a structure that the file hasn't.
    Missing { structure: String },
    /// Its last point isn't its first, as a boundary's and a box's must be.
    NotClosed,
    /// It has a count of points that its kind doesn't allow: at least four
    /// for a boundary, two for a path, five for a box, one to fifty for a
    /// node. A file can't hold a box's or a node's, which reading refuses,
    /// but values may.
    Points { count: usize, allowed: &'static str },
    /// Its path type isn't one that the format has: 0, 1, 2 or 4 for a
    /// path, 0, 1 or 2 for a label, which KLayout reads as 0, so that the
    /// shape changes.
    PathType { path_type: i16 },
    /// Its magnification isn't positive.
    Magnification { magnification: f64 },
    /// An array's columns or rows aren't positive.
    ArrayCount { columns: i16, rows: i16 },
    /// A property's attribute isn't 1 to 127.
    PropertyAttribute { attribute: i16 },
    /// A property's value is longer than the format's 126 characters.
    LongPropertyValue { attribute: i16, length: usize },
    /// Two of its properties have one attribute, which the format's
    /// properties, one value per attribute, can't hold.
    RepeatedAttribute { attribute: i16 },
    /// A label's string is longer than the format's 512 characters.
    LongString { length: usize },
}

fn real_words(real: Real) -> String {
    format!("{}", real.to_f64())
}

impl fmt::Display for FileProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(message) => f.write_str(message),
            Self::HeaderRecords(message) => write!(f, "in the library's header, {message}"),
            Self::Units(units) => write!(
                f,
                "its units, {} user units and {} m per database unit, aren't both positive",
                real_words(units.user_units_per_database_unit),
                real_words(units.metres_per_database_unit)
            ),
            Self::Unnamed { index } => write!(f, "structure {index} has no name"),
            Self::Duplicate { name, count } => write!(f, "{count} structures are named `{name}`"),
            Self::Recursive { structures } => {
                let names: Vec<String> =
                    structures.iter().map(|name| format!("`{name}`")).collect();
                if let [name] = names.as_slice() {
                    write!(f, "structure {name} places itself")
                } else {
                    write!(
                        f,
                        "structures {} place one another in a cycle",
                        names.join(", ")
                    )
                }
            }
            Self::Element {
                structure,
                element,
                record,
                problem,
            } => {
                write!(f, "structure `{structure}`, element {element} ({record}): ")?;
                match problem {
                    ElementProblem::Missing { structure } => {
                        write!(f, "places `{structure}`, which the file hasn't")
                    }
                    ElementProblem::NotClosed => f.write_str("its last point isn't its first"),
                    ElementProblem::Points { count, allowed } => {
                        write!(f, "has {count} points, where it has {allowed}")
                    }
                    ElementProblem::PathType { path_type } => {
                        write!(f, "its path type {path_type} isn't one that the format has")
                    }
                    ElementProblem::Magnification { magnification } => {
                        write!(f, "its magnification {magnification} isn't positive")
                    }
                    ElementProblem::ArrayCount { columns, rows } => {
                        write!(
                            f,
                            "its {columns} columns and {rows} rows aren't both positive"
                        )
                    }
                    ElementProblem::PropertyAttribute { attribute } => {
                        write!(f, "its property's attribute {attribute} isn't 1 to 127")
                    }
                    ElementProblem::LongPropertyValue { attribute, length } => {
                        write!(
                            f,
                            "its property {attribute}'s value of {length} characters is longer than 126"
                        )
                    }
                    ElementProblem::RepeatedAttribute { attribute } => {
                        write!(f, "two of its properties have attribute {attribute}")
                    }
                    ElementProblem::LongString { length } => {
                        write!(f, "its string of {length} characters is longer than 512")
                    }
                }
            }
        }
    }
}

/// What in the file that `bytes` hold the tools would refuse: none for a
/// valid file. Reading stops at the first record that breaks the grammar,
/// which is then the one problem.
#[must_use]
pub fn check_file(bytes: &[u8]) -> Vec<FileProblem> {
    match crate::read(bytes) {
        Ok(library) => check(&library),
        Err(error) => vec![FileProblem::Unreadable(error.to_string())],
    }
}

/// What in `library` the tools would refuse: none for a valid file. The
/// problems come in the file's order, the library's first, then each
/// structure's, then the cycles.
#[must_use]
pub fn check(library: &Library) -> Vec<FileProblem> {
    let mut problems = Vec::new();
    let header = options_problem(&library.options);
    if let Some(problem) = header {
        problems.push(FileProblem::HeaderRecords(problem));
    }
    let units = library.units;
    let positive = |real: Real| {
        let value = real.to_f64();
        value.is_finite() && value > 0.0
    };
    if !positive(units.user_units_per_database_unit) || !positive(units.metres_per_database_unit) {
        problems.push(FileProblem::Units(units));
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for structure in &library.structures {
        *counts.entry(structure.name.as_str()).or_default() += 1;
    }
    let mut reported = HashSet::new();
    let indices = library.indices();
    for (index, structure) in library.structures.iter().enumerate() {
        if structure.name.is_empty() {
            problems.push(FileProblem::Unnamed { index });
        }
        let count = counts[structure.name.as_str()];
        if count > 1 && reported.insert(structure.name.as_str()) {
            problems.push(FileProblem::Duplicate {
                name: structure.name.clone(),
                count,
            });
        }
        for (position, element) in structure.elements.iter().enumerate() {
            for problem in element_problems(element, &indices) {
                problems.push(FileProblem::Element {
                    structure: structure.name.clone(),
                    element: position,
                    record: element.kind.record_name(),
                    problem,
                });
            }
        }
    }
    problems.extend(
        cycles(library, &indices)
            .into_iter()
            .map(|structures| FileProblem::Recursive { structures }),
    );
    problems
}

fn closed(points: &[Point]) -> bool {
    points.first() == points.last()
}

fn element_problems(element: &Element, indices: &HashMap<&str, usize>) -> Vec<ElementProblem> {
    let mut problems = Vec::new();
    let mut count = |count: usize, ok: bool, allowed: &'static str| {
        if !ok {
            problems.push(ElementProblem::Points { count, allowed });
        }
    };
    let mut transform = None;
    let mut path_type = None;
    match &element.kind {
        ElementKind::Boundary(boundary) => {
            let n = boundary.points.len();
            count(n, n >= 4, "at least four");
            if !closed(&boundary.points) {
                problems.push(ElementProblem::NotClosed);
            }
        }
        ElementKind::Path(path) => {
            let n = path.points.len();
            count(n, n >= 2, "at least two");
            path_type = path
                .path_type
                .map(|value| (value, [0, 1, 2, 4].contains(&value)));
        }
        ElementKind::Box(element) => {
            let n = element.points.len();
            count(n, n == 5, "five");
            if !closed(&element.points) {
                problems.push(ElementProblem::NotClosed);
            }
        }
        ElementKind::Node(node) => {
            let n = node.points.len();
            count(n, (1..=50).contains(&n), "one to fifty");
        }
        ElementKind::Text(text) => {
            transform = text.transform;
            path_type = text
                .path_type
                .map(|value| (value, [0, 1, 2].contains(&value)));
            let length = text.string.chars().count();
            if length > 512 {
                problems.push(ElementProblem::LongString { length });
            }
        }
        ElementKind::Reference(reference) => {
            transform = reference.transform;
            if !indices.contains_key(reference.structure.as_str()) {
                problems.push(ElementProblem::Missing {
                    structure: reference.structure.clone(),
                });
            }
            if let Some(array) = reference.array
                && (array.columns < 1 || array.rows < 1)
            {
                problems.push(ElementProblem::ArrayCount {
                    columns: array.columns,
                    rows: array.rows,
                });
            }
        }
    }
    if let Some((path_type, false)) = path_type {
        problems.push(ElementProblem::PathType { path_type });
    }
    if let Some(magnification) = transform
        .and_then(|transform| transform.magnification)
        .map(Real::to_f64)
        && !(magnification.is_finite() && magnification > 0.0)
    {
        problems.push(ElementProblem::Magnification { magnification });
    }
    let mut attributes = HashSet::new();
    for property in &element.properties {
        let attribute = property.attribute;
        if !(1..=127).contains(&attribute) {
            problems.push(ElementProblem::PropertyAttribute { attribute });
        }
        let length = property.value.chars().count();
        if length > 126 {
            problems.push(ElementProblem::LongPropertyValue { attribute, length });
        }
        if !attributes.insert(attribute) {
            problems.push(ElementProblem::RepeatedAttribute { attribute });
        }
    }
    problems
}

/// The structures that place themselves, directly or through one another:
/// each strongly connected set of the references' graph that has a cycle,
/// its names in the file's order, the sets in the order of their first
/// structure. Tarjan's algorithm, iterative, so that a deep hierarchy
/// needs no deep stack.
fn cycles(library: &Library, indices: &HashMap<&str, usize>) -> Vec<Vec<String>> {
    let edges: Vec<Vec<usize>> = library
        .structures
        .iter()
        .map(|structure| {
            let mut targets: Vec<usize> = structure
                .elements
                .iter()
                .filter_map(|element| match &element.kind {
                    ElementKind::Reference(reference) => {
                        indices.get(reference.structure.as_str()).copied()
                    }
                    _ => None,
                })
                .collect();
            targets.sort_unstable();
            targets.dedup();
            targets
        })
        .collect();
    let n = edges.len();
    let mut order = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut next = 0;
    let mut found = Vec::new();
    for root in 0..n {
        if order[root] != usize::MAX {
            continue;
        }
        // Each frame is a structure and the index of its next edge.
        let mut frames = vec![(root, 0)];
        order[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(&(node, edge)) = frames.last() {
            if let Some(&target) = edges[node].get(edge) {
                let top = frames.len() - 1;
                frames[top].1 += 1;
                if order[target] == usize::MAX {
                    order[target] = next;
                    low[target] = next;
                    next += 1;
                    stack.push(target);
                    on_stack[target] = true;
                    frames.push((target, 0));
                } else if on_stack[target] {
                    low[node] = low[node].min(order[target]);
                }
                continue;
            }
            frames.pop();
            if let Some(&(parent, _)) = frames.last() {
                low[parent] = low[parent].min(low[node]);
            }
            if low[node] == order[node] {
                let mut members = Vec::new();
                while let Some(member) = stack.pop() {
                    on_stack[member] = false;
                    members.push(member);
                    if member == node {
                        break;
                    }
                }
                if members.len() > 1 || edges[node].contains(&node) {
                    members.sort_unstable();
                    found.push(members);
                }
            }
        }
    }
    found.sort_unstable();
    found
        .into_iter()
        .map(|members| {
            members
                .into_iter()
                .map(|index| library.structures[index].name.clone())
                .collect()
        })
        .collect()
}
