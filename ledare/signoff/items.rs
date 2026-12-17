// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! How every check of a hazard names a device in its items, as a block
//! lists it in `known_violations`, as items.py named it
//! (proposals/done/layout_in_rust.md, step 14a): a crate of its own, with a
//! binding of its own, `ledare.signoff._items`, so that the sign-off
//! checks' program and the programs of the checks that read the pool,
//! which carry neither the catalogue nor the sign-off report's crate, name
//! a device one way (decisions/signoff.md, "A check's accepted shortfalls
//! are entries of `known_violations`, ..."), written by the references'
//! crate, `circuit_references` (proposals/done/names_and_terminals.md,
//! "References").

/// Device `name` of the module that `instances` place, as an item names
/// it: of the block's own module by its name, "M3", and of a placed block
/// by the path of its instances and the device, "/" between them, "X1/M3",
/// "X1/X3/M3", as a reference names it.
pub fn device<S: AsRef<str>>(instances: &[S], name: &str) -> String {
    circuit_references::join(
        instances
            .iter()
            .map(AsRef::as_ref)
            .chain(std::iter::once(name)),
    )
}

/// A matched group of the module that `instances` place, `members` in
/// their order, as an item names it: of the block's own module by its
/// members, "+" between them, "M1+M2", and of a placed block after the path
/// of its instances, "X1/M1+M2", as a reference names a group.
pub fn group<S: AsRef<str>, M: AsRef<str>>(instances: &[S], members: &[M]) -> String {
    device(
        instances,
        &circuit_references::group(members.iter().map(AsRef::as_ref)),
    )
}

/// An electrical element of a matched group of resistors or capacitors, the
/// members on the same two nets, `members` in their order, as the symmetry
/// check names a side of its coupling's comparisons: a member alone by its
/// name, "C6", and several by their names joined as a group's are, in
/// braces, "{C7_0+C7_2}", a label that no reference can be, so that no
/// listing names it (decisions/signoff.md, "The symmetry test's coupling of
/// a group of resistors or capacitors compares its electrical elements,
/// ...").
pub fn element<M: AsRef<str>>(members: &[M]) -> String {
    match members {
        [member] => member.as_ref().to_string(),
        _ => format!(
            "{{{}}}",
            circuit_references::group(members.iter().map(AsRef::as_ref))
        ),
    }
}

/// A part of a name in natural order: non-digit runs (`Text`) before ASCII
/// digit runs (`Number`), with numbers ordered by numeric value and no digit
/// cap.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NamePart {
    /// A run of characters that aren't ASCII digits (`'0'..='9'`).
    Text(String),
    /// A run of ASCII digits, stored without leading `'0'`s, ordered by length
    /// then digits so two numbers compare by numeric value.
    Number(usize, String),
}

/// `name`'s key in natural order (M9 before M10): alternating runs of
/// non-ASCII-digit text and ASCII digits (`'0'..='9'`), comparing digit runs
/// by numeric value with no digit cap.
pub fn natural(name: &str) -> Vec<NamePart> {
    let mut parts = Vec::new();
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let digit = bytes[i].is_ascii_digit();
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() == digit {
            i += 1;
        }
        let part = &name[start..i];
        if digit {
            let value = part.trim_start_matches('0').to_owned();
            parts.push(NamePart::Number(value.len(), value));
        } else {
            parts.push(NamePart::Text(part.to_owned()));
        }
    }
    parts
}

/// Device `name` of the module placed at `path`, the instances' names
/// joined by "/" as `Cell.flat` joins them, "" for the block's own, as an
/// item names it, as the tap distance does: "M3", "XC/M3", "X1/X3/M3".
pub fn flat_device(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        circuit_references::join([path, name])
    }
}

/// The placements of a walk of a block's hierarchy: the block's own module,
/// `ROOT`, and each module that an instance places within another's
/// placement, by that placement and the instance's name, so that a walk
/// names a placed module by the path of its instances, "X1/X3", without
/// copying its parent's path for each of its children, as a chain of
/// placements would cost its depth's square. A placement whose branch the
/// walk has left is released, and its slot reused, so that the walk holds
/// those of its branch and their pending siblings alone.
#[derive(Clone, Debug)]
pub struct Placements<'a> {
    /// Each slot's placement, its parent and its instance's name; the
    /// root's are its own and "".
    placed: Vec<(usize, &'a str)>,
    /// The slots released, to reuse.
    free: Vec<usize>,
    /// The most placements held at once.
    peak: usize,
}

impl Default for Placements<'_> {
    fn default() -> Self {
        Placements {
            placed: vec![(ROOT, "")],
            free: Vec::new(),
            peak: 1,
        }
    }
}

/// The block's own module's placement.
pub const ROOT: usize = 0;

impl<'a> Placements<'a> {
    /// The module that `instance` places within `parent`'s placement.
    pub fn place(&mut self, parent: usize, instance: &'a str) -> usize {
        let at = match self.free.pop() {
            Some(at) => {
                self.placed[at] = (parent, instance);
                at
            }
            None => {
                self.placed.push((parent, instance));
                self.placed.len() - 1
            }
        };
        self.peak = self.peak.max(self.placed.len() - self.free.len());
        at
    }

    /// Releases `at`, whose branch the walk has left, and whose children
    /// it has released; never the root.
    pub fn release(&mut self, at: usize) {
        if at != ROOT {
            self.free.push(at);
        }
    }

    /// The most placements that the walk held at once.
    pub fn peak(&self) -> usize {
        self.peak
    }

    /// The instances that place `at`, from the block's own module down;
    /// none of the root.
    pub fn path(&self, mut at: usize) -> Vec<&'a str> {
        let mut path = Vec::new();
        while at != ROOT {
            let (parent, instance) = self.placed[at];
            path.push(instance);
            at = parent;
        }
        path.reverse();
        path
    }
}

/// A module placed within itself, at any depth, which the Python's
/// recursion met again until it raised a `RecursionError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cycle;

/// A depth-first walk of a block's hierarchy, with a stack of its own, of
/// steps `T`: each step visited is entered by its key, its module or a
/// module and a net, which its branch holds until the walk leaves it, so
/// that a key met again on its own branch is a [`Cycle`], as the Python's
/// recursion was; and its placement released when the walk leaves it.
#[derive(Debug)]
pub struct Walk<'a, K, T> {
    pub placements: Placements<'a>,
    active: std::collections::HashSet<K>,
    pending: Vec<Step<K, T>>,
}

#[derive(Debug)]
enum Step<K, T> {
    Visit(T),
    Leave(usize, K),
}

impl<'a, K: std::hash::Hash + Eq + Clone, T> Walk<'a, K, T> {
    /// A walk from `first`.
    pub fn new(first: T) -> Self {
        Walk {
            placements: Placements::default(),
            active: std::collections::HashSet::new(),
            pending: vec![Step::Visit(first)],
        }
    }

    /// The next step to visit, leaving each branch that is done.
    pub fn visit(&mut self) -> Option<T> {
        loop {
            match self.pending.pop()? {
                Step::Visit(step) => return Some(step),
                Step::Leave(at, key) => {
                    self.active.remove(&key);
                    self.placements.release(at);
                }
            }
        }
    }

    /// Enters the step just visited, by `key`, placed at `at`, whose
    /// children the caller pushes next; a [`Cycle`] where its branch holds
    /// `key` already.
    pub fn enter(&mut self, key: K, at: usize) -> Result<(), Cycle> {
        if !self.active.insert(key.clone()) {
            return Err(Cycle);
        }
        self.pending.push(Step::Leave(at, key));
        Ok(())
    }

    /// A step to visit after those pushed after it: the caller pushes a
    /// step's children last first.
    pub fn push(&mut self, step: T) {
        self.pending.push(Step::Visit(step));
    }

    /// The placement of `instance` within `parent`'s.
    pub fn place(&mut self, parent: usize, instance: &'a str) -> usize {
        self.placements.place(parent, instance)
    }

    /// The instances that place `at`.
    pub fn path(&self, at: usize) -> Vec<&'a str> {
        self.placements.path(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_of_the_blocks_module_and_of_placed_blocks() {
        assert_eq!(device::<&str>(&[], "M3"), "M3");
        assert_eq!(device(&["X1"], "M3"), "X1/M3");
        assert_eq!(device(&["X1", "X3"], "M3"), "X1/X3/M3");
        // Empty names are kept as they are, as Python's join kept them.
        assert_eq!(device(&["", ""], ""), "//");
    }

    #[test]
    fn a_group_of_the_blocks_module_and_of_placed_blocks() {
        assert_eq!(group::<&str, _>(&[], &["M1", "M2"]), "M1+M2");
        assert_eq!(group(&["X1"], &["M1", "M2"]), "X1/M1+M2");
        assert_eq!(group(&["X1", "X3"], &["M1", "M2", "M3"]), "X1/X3/M1+M2+M3");
    }

    #[test]
    fn an_element_of_one_member_and_of_several() {
        assert_eq!(element(&["C6"]), "C6");
        assert_eq!(element(&["C7_0", "C7_2"]), "{C7_0+C7_2}");
        assert_eq!(element(&["R1", "R2", "R3"]), "{R1+R2+R3}");
    }

    #[test]
    fn names_in_natural_ascii_order() {
        let mut names = vec!["M10", "M9", "X1/X2/M3", "X1/M3", "a", "M", "M01b", "M1a"];
        names.sort_by_cached_key(|n| natural(n));
        assert_eq!(
            names,
            ["M", "M1a", "M01b", "M9", "M10", "X1/M3", "X1/X2/M3", "a"]
        );
        assert_eq!(natural("M007"), natural("M7"));
        assert_eq!(natural("0"), vec![NamePart::Number(0, String::new())]);
        assert!(natural("0") < natural("1"));
        // Non-ASCII digits and superscripts are plain text, not numbers.
        assert_eq!(
            natural("M\u{661}\u{662}"),
            vec![NamePart::Text("M\u{661}\u{662}".to_owned())]
        );
        assert_eq!(
            natural("M1\u{b2}"),
            vec![
                NamePart::Text("M".to_owned()),
                NamePart::Number(1, "1".to_owned()),
                NamePart::Text("\u{b2}".to_owned()),
            ]
        );
        // No 4300-digit cap: arbitrarily long ASCII digit runs compare by value.
        let long_a = format!("M{}", "1".repeat(4301));
        let long_b = format!("M{}", "1".repeat(5000));
        assert!(natural("M2") < natural(&long_a));
        assert!(natural(&long_a) < natural(&long_b));
    }

    #[test]
    fn a_device_by_its_flat_path() {
        assert_eq!(flat_device("", "M3"), "M3");
        assert_eq!(flat_device("X1/X3", "M3"), device(&["X1", "X3"], "M3"));
        // A path of an empty name, as Python's `split` keeps it.
        assert_eq!(flat_device("/", "M3"), device(&["", ""], "M3"));
    }

    #[test]
    fn a_placements_path() {
        let mut placements = Placements::default();
        let x1 = placements.place(ROOT, "X1");
        let x3 = placements.place(x1, "X3");
        let x2 = placements.place(ROOT, "X2");
        assert_eq!(placements.path(ROOT), Vec::<&str>::new());
        assert_eq!(placements.path(x3), ["X1", "X3"]);
        assert_eq!(placements.path(x2), ["X2"]);
        // Released, its slot is reused, and the most held at once kept.
        placements.release(x3);
        let x4 = placements.place(x1, "X4");
        assert_eq!(x4, x3);
        assert_eq!(placements.path(x4), ["X1", "X4"]);
        assert_eq!(placements.peak(), 4);
    }

    /// A walk of a module placing itself within a child: the second entry
    /// on its own branch is a cycle, and a module met again on another
    /// branch isn't.
    #[test]
    fn a_walks_cycles_are_its_own_branchs() {
        let mut walk: Walk<'_, &str, (&str, usize)> = Walk::new(("top", ROOT));
        let mut seen = Vec::new();
        let tree: &[(&str, &[&str])] = &[
            ("top", &["a", "b"]),
            ("a", &["leaf"]),
            ("b", &["leaf"]),
            ("leaf", &[]),
        ];
        while let Some((name, at)) = walk.visit() {
            walk.enter(name, at).unwrap();
            seen.push(name);
            let children = tree.iter().find(|(n, _)| *n == name).unwrap().1;
            for child in children.iter().rev() {
                let inner = walk.place(at, child);
                walk.push((child, inner));
            }
        }
        assert_eq!(seen, ["top", "a", "leaf", "b", "leaf"]);
        let mut walk: Walk<'_, &str, &str> = Walk::new("top");
        let first = walk.visit().unwrap();
        walk.enter(first, ROOT).unwrap();
        walk.push("top");
        let again = walk.visit().unwrap();
        assert_eq!(walk.enter(again, ROOT), Err(Cycle));
    }
}
