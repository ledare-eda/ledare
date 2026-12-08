// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A tree's nets, as cell.py's `Nets` names them: the nets of the cells
//! placed in the top, at every level, as the top names them, a placed
//! block's port by the net that its instance joins it to, through the
//! netlist of the module that the cell is named after, and its other nets
//! by their path, "X1/mid".
//!
//! The Python visited the cells from the top down, each placed cell's path
//! given its port's nets and the prefix of its other nets, in a dict by its
//! path as `Cell.walk` names it, the last visited of a path the one kept;
//! a cell whose module the circuit hasn't, or whose module has no netlist,
//! it named but didn't visit below. Here the same, in the same order, on a
//! stack of its own, so that a hierarchy of any depth is named, where the
//! Python's recursion passed the interpreter's depth (RecursionError); and
//! each path is found by its hash, made of its instances' names as the
//! visit goes, so that the visit makes no path's text, whose lengths add
//! up as the square of a chain's depth: a path's text is made only where a
//! name asked of it holds it.

use crate::{Name, Tree};
use circuit_rust_proto::ledare::{Module, Package, module};
use std::cell::OnceCell;
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::rc::Rc;

/// The modulus of a path's hash, the prime 2^61 - 1.
const MODULUS: u64 = (1 << 61) - 1;

#[cfg(test)]
thread_local! {
    /// The bytes that the paths' hashes and comparisons have read on this
    /// thread, which a test counts.
    pub(crate) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts `bytes` read of a name or a path.
fn read(bytes: usize) {
    #[cfg(test)]
    READ.with(|read| read.set(read.get() + bytes));
    #[cfg(not(test))]
    let _ = bytes;
}

fn multiply(a: u64, b: u64) -> u64 {
    let product = u128::from(a) * u128::from(b);
    let folded = (product & u128::from(MODULUS)) + (product >> 61);
    let folded = (folded & u128::from(MODULUS)) + (folded >> 61);
    let folded = folded as u64;
    if folded >= MODULUS {
        folded - MODULUS
    } else {
        folded
    }
}

fn add(a: u64, b: u64) -> u64 {
    let sum = a + b;
    if sum >= MODULUS { sum - MODULUS } else { sum }
}

/// A text's hash: its bytes as the digits of a number in `base`, modulo
/// `MODULUS`, and `base` to the power of its length, by which a text's
/// hash is followed by another's.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Hashed {
    value: u64,
    power: u64,
}

impl Hashed {
    const EMPTY: Hashed = Hashed { value: 0, power: 1 };

    fn of(text: &[u8], base: u64) -> Hashed {
        read(text.len());
        text.iter().fold(Hashed::EMPTY, |found, &byte| Hashed {
            value: add(multiply(found.value, base), u64::from(byte) + 1),
            power: multiply(found.power, base),
        })
    }

    /// This text followed by `after`.
    fn then(self, after: Hashed) -> Hashed {
        Hashed {
            value: add(multiply(self.value, after.power), after.value),
            power: multiply(self.power, after.power),
        }
    }
}

/// What a net of a placed cell's port is named: "" for no net, or net
/// `net` of the cell visited at `node`, its prefix and the net.
#[derive(Clone, Debug)]
enum Named {
    Nothing,
    Of { node: usize, net: Rc<str> },
}

/// A placed cell, as the visit met it: the node that placed it, None at
/// the top, and its instance's name; its path's length and hash, as
/// `Cell.walk` names it (`f"{path}/{name}" if path else name`); and what
/// its ports' nets are named.
struct Node {
    parent: Option<usize>,
    name: Rc<str>,
    length: usize,
    hash: Hashed,
    ports: HashMap<Rc<str>, Named>,
    children: HashMap<Rc<str>, usize>,
}

/// The nets of a tree's cells, as cell.py's `Nets` names them.
pub struct Nets {
    nodes: Vec<Node>,
    /// The nodes of each path's hash and length, in the order visited:
    /// the last whose path is a path asked for is its, as the Python's
    /// dict kept the last of a path.
    paths: HashMap<(Hashed, usize), Vec<usize>>,
    base: u64,
    /// Lazily populated set of node indices whose rendered net prefix
    /// (`prefix(node)`) is shared by at least one other distinct node.
    ambiguous_prefixes: OnceCell<HashSet<usize>>,
}

/// A module's netlist's instances by their names, the last of a name, as
/// the Python's dict kept it.
type Netlist<'p> = HashMap<Name<'p>, &'p circuit_rust_proto::ledare::Instance>;

/// A frame of the visit: its node, its cell's place among the cells made,
/// and how many of its instances it has visited.
struct Frame {
    node: usize,
    cell: usize,
    next: usize,
}

#[cfg(test)]
thread_local! {
    /// The netlists' instances that the visit has read into its maps on
    /// this thread, which a test counts.
    pub(crate) static MAPPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Nets {
    /// The nets of the cell made at `at` of `tree` and of the cells below
    /// it, as cell.py's `Nets(cell, package)` of that cell names them: its
    /// own nets, its ports among them, by their own names, and its cells'
    /// as it names them. The cells are named after the modules of
    /// `package`, whose instances are named as the cells' instances are:
    /// the modules by their names, the last of a name, as the Python's
    /// dict kept it.
    ///
    /// Each cell's module's netlist is read into a map once, by the cell's
    /// place among the cells made, however often the cell is placed, and
    /// not for a cell that places nothing, whose visit reads none of it,
    /// where the Python read the netlist anew at each visit of the cell.
    pub fn new(tree: &Tree, at: usize, package: &Package) -> Nets {
        if tree.cells()[at].instances.is_empty() {
            return Nets::leaf();
        }
        let mut modules: HashMap<&str, &Module> = HashMap::with_capacity(package.modules.len());
        for module in &package.modules {
            modules.insert(module.name.as_str(), module);
        }
        Nets::with_modules(tree, at, &modules)
    }

    /// As [`Nets::new`], reading the circuit's modules from `modules`, a map
    /// by name holding the last module of each name in the package.
    pub fn with_modules(tree: &Tree, at: usize, modules: &HashMap<&str, &Module>) -> Nets {
        if tree.cells()[at].instances.is_empty() {
            return Nets::leaf();
        }
        // A base for the hashes that no input can choose, from the
        // process's random state.
        let base = RandomState::new().hash_one(0x5eed_u64) % (MODULUS - 256) + 256;
        let mut nets = Nets {
            nodes: Vec::new(),
            paths: HashMap::new(),
            base,
            ambiguous_prefixes: OnceCell::new(),
        };
        // Each visited cell's netlist's map, once read: None for a cell
        // whose module the circuit hasn't, or has no netlist; keyed by cell
        // so reading a placed cell in a large tree costs only what it
        // visits, not the tree's whole cell table.
        let mut netlists: HashMap<usize, Option<Netlist<'_>>> = HashMap::new();
        let top = nets.push(None, Rc::from(""), HashMap::new());
        let mut stack: Vec<Frame> = Vec::new();
        if Nets::visits(tree, modules, &mut netlists, at) {
            stack.push(Frame {
                node: top,
                cell: at,
                next: 0,
            });
        }
        while let Some(frame) = stack.last_mut() {
            let Some(instance) = tree.cells()[frame.cell].instances.get(frame.next) else {
                stack.pop();
                continue;
            };
            frame.next += 1;
            let (node, cell) = (frame.node, instance.cell);
            // The port's nets, as the netlist's instance of the cell's
            // instance's name joins them, each named as this cell names
            // it, the last of a port, as the Python's dict kept it.
            let mut ports = HashMap::new();
            let placed = netlists
                .get(&frame.cell)
                .and_then(Option::as_ref)
                .and_then(|netlist| netlist.get(&Name(&instance.name)));
            if let Some(placed) = placed {
                for connection in &placed.connections {
                    let named = nets.named(node, &connection.net);
                    ports.insert(Rc::from(connection.port.as_str()), named);
                }
            }
            let child = nets.push(Some(node), Rc::from(instance.name.as_str()), ports);
            if Nets::visits(tree, modules, &mut netlists, cell) {
                stack.push(Frame {
                    node: child,
                    cell,
                    next: 0,
                });
            }
        }
        nets
    }

    /// The nets of a cell that places no other: its own root node alone,
    /// reading no module.
    fn leaf() -> Nets {
        let base = RandomState::new().hash_one(0x5eed_u64) % (MODULUS - 256) + 256;
        let mut nets = Nets {
            nodes: Vec::new(),
            paths: HashMap::new(),
            base,
            ambiguous_prefixes: OnceCell::new(),
        };
        nets.push(None, Rc::from(""), HashMap::new());
        nets
    }

    /// Whether the visit goes below the cell made at `cell`: where it
    /// places a cell, and the circuit has a module of its name with a
    /// netlist, whose map it reads, once; the Python didn't visit below a
    /// cell of no module or of one with no netlist, and found nothing
    /// below one that places nothing.
    fn visits<'p>(
        tree: &Tree,
        modules: &HashMap<&str, &'p Module>,
        netlists: &mut HashMap<usize, Option<Netlist<'p>>>,
        cell: usize,
    ) -> bool {
        if tree.cells()[cell].instances.is_empty() {
            return false;
        }
        let netlist = netlists.entry(cell).or_insert_with(|| {
            let module = modules.get(tree.name(cell))?;
            let Some(module::Body::Netlist(netlist)) = &module.body else {
                return None;
            };
            #[cfg(test)]
            MAPPED.with(|read| read.set(read.get() + netlist.instances.len()));
            Some(
                netlist
                    .instances
                    .iter()
                    .map(|instance| (Name(&instance.name), instance))
                    .collect(),
            )
        });
        netlist.is_some()
    }

    /// A node placed by `parent` under `name`, its path found by its hash.
    fn push(
        &mut self,
        parent: Option<usize>,
        name: Rc<str>,
        ports: HashMap<Rc<str>, Named>,
    ) -> usize {
        let (length, hash) = match parent {
            None => (0, Hashed::EMPTY),
            Some(parent) => {
                let parent = &self.nodes[parent];
                let own = Hashed::of(name.as_bytes(), self.base);
                if parent.length == 0 {
                    (name.len(), own)
                } else {
                    let slash = Hashed::of(b"/", self.base);
                    (
                        parent.length + 1 + name.len(),
                        parent.hash.then(slash).then(own),
                    )
                }
            }
        };
        let at = self.nodes.len();
        if let Some(parent) = parent {
            self.nodes[parent].children.insert(name.clone(), at);
        }
        self.nodes.push(Node {
            parent,
            name,
            length,
            hash,
            ports,
            children: HashMap::new(),
        });
        self.paths.entry((hash, length)).or_default().push(at);
        at
    }

    /// What net `net` of the cell visited at `node` is named: "" for "",
    /// its port's net where it is one of its ports, else its prefix's.
    fn named(&self, node: usize, net: &str) -> Named {
        if net.is_empty() {
            return Named::Nothing;
        }
        match self.nodes[node].ports.get(net) {
            Some(named) => named.clone(),
            None => Named::Of {
                node,
                net: Rc::from(net),
            },
        }
    }

    /// The nets of the cell placed at `path`, a path as `Cell.walk` or
    /// `Cell.flat` names it, found once, for the nets asked of it: the
    /// last visited of that path, or, where none was, none, whose nets are
    /// named by the path itself, as the Python named them.
    pub fn at<'n>(&'n self, path: &'n str) -> At<'n> {
        let key = (Hashed::of(path.as_bytes(), self.base), path.len());
        let node = self.paths.get(&key).and_then(|nodes| {
            nodes
                .iter()
                .rev()
                .copied()
                .find(|&node| self.is_path(node, path.as_bytes()))
        });
        At {
            nets: self,
            path,
            node,
        }
    }

    /// The nets of the cell reached by stepping through `segments` from the
    /// root of this `Nets` tree, without splitting or joining on `'/'`.
    /// Unlike [`Nets::at`], an instance named `"A/B"` never collides with
    /// `"A"` placing `"B"`. Where any segment was not visited (for example,
    /// below a cell whose module has no netlist), falls back to prefixing
    /// with `path`.
    pub fn at_segments<'n>(&'n self, segments: &[&str], path: &'n str) -> At<'n> {
        let mut node = Some(0usize);
        for &segment in segments {
            node = node.and_then(|at| self.nodes[at].children.get(segment).copied());
        }
        At {
            nets: self,
            path,
            node,
        }
    }

    /// Whether `node`'s rendered net prefix (`prefix(node)`) is shared by at
    /// least one other distinct node in this `Nets` tree (for example, literal
    /// `"A/B"` and nested `"A"` -> `"B"` both rendering `"A/B/"`). Computed
    /// lazily once per `Nets`, with an O(N) zero-allocation fast path whenever
    /// no non-root placement name is empty or contains `'/'`.
    pub fn is_ambiguous_prefix(&self, node: usize) -> bool {
        self.ambiguous_prefixes
            .get_or_init(|| {
                let any_special = self
                    .nodes
                    .iter()
                    .skip(1)
                    .any(|n| n.name.is_empty() || n.name.contains('/'));
                if !any_special {
                    return HashSet::new();
                }
                let mut groups: HashMap<String, Vec<usize>> =
                    HashMap::with_capacity(self.nodes.len());
                for idx in 0..self.nodes.len() {
                    let mut p = String::new();
                    self.prefix(idx, &mut p);
                    groups.entry(p).or_default().push(idx);
                }
                let mut ambiguous = HashSet::new();
                for nodes in groups.into_values() {
                    if nodes.len() > 1 {
                        ambiguous.extend(nodes);
                    }
                }
                ambiguous
            })
            .contains(&node)
    }

    /// Net `net` of the cell placed at `path`, as the cell names it; "" for
    /// no net (`Nets.net`).
    pub fn net(&self, path: &str, net: &str) -> String {
        self.at(path).net(net)
    }

    /// Whether `path` is the path of the cell visited at `node`, read from
    /// its end, a name at a time.
    fn is_path(&self, node: usize, path: &[u8]) -> bool {
        if self.nodes[node].length != path.len() {
            return false;
        }
        let mut end = path.len();
        let mut at = node;
        loop {
            let found = &self.nodes[at];
            let Some(parent) = found.parent else {
                return end == 0;
            };
            let name = found.name.as_bytes();
            read(name.len());
            if self.nodes[parent].length == 0 {
                return &path[..end] == name;
            }
            let start = end - name.len();
            if &path[start..end] != name || path[start - 1] != b'/' {
                return false;
            }
            end = start - 1;
            at = parent;
        }
    }

    /// The prefix of the nets of the cell visited at `node`: its instances'
    /// names from the top, each followed by "/", "" at the top.
    fn prefix(&self, node: usize, into: &mut String) {
        let mut names = Vec::new();
        let mut at = node;
        while let Some(parent) = self.nodes[at].parent {
            names.push(&*self.nodes[at].name);
            at = parent;
        }
        for name in names.iter().rev() {
            into.push_str(name);
            into.push('/');
        }
    }

    fn render(&self, named: &Named) -> String {
        match named {
            Named::Nothing => String::new(),
            Named::Of { node, net } => {
                let mut found = String::new();
                self.prefix(*node, &mut found);
                found.push_str(net);
                found
            }
        }
    }
}

/// The nets of a placed cell (`Nets::at`).
pub struct At<'n> {
    nets: &'n Nets,
    path: &'n str,
    node: Option<usize>,
}

impl At<'_> {
    /// Net `net` of the cell, as the top names it: "" for no net; the net
    /// that its instance joins its port to, where it is a port that the
    /// netlist's instance joins; else the net by its path, its prefix and
    /// the net, a cell that the visit didn't meet's prefix its path and
    /// "/", as `Nets.net` named it.
    pub fn net(&self, net: &str) -> String {
        if net.is_empty() {
            return String::new();
        }
        match self.node {
            Some(node) => self.nets.render(&self.nets.named(node, net)),
            None if self.path.is_empty() => net.to_string(),
            None => format!("{}/{net}", self.path),
        }
    }

    /// Like [`At::net`], also returning the canonical structural origin
    /// `(origin_node, local_net)` when the placement was visited in `Nets`
    /// (`None` for an empty net or an unvisited placement) and whether
    /// `origin_node` shares a rendered prefix with another distinct placement
    /// in this `Nets` tree.
    pub fn resolve(&self, net: &str) -> (String, Option<(usize, Rc<str>)>, bool) {
        if net.is_empty() {
            return (String::new(), None, false);
        }
        match self.node {
            Some(node) => match self.nets.named(node, net) {
                Named::Nothing => (String::new(), None, false),
                Named::Of { node, net } => {
                    let rendered = self.nets.render(&Named::Of {
                        node,
                        net: net.clone(),
                    });
                    let ambiguous = self.nets.is_ambiguous_prefix(node);
                    (rendered, Some((node, net)), ambiguous)
                }
            },
            None if self.path.is_empty() => (net.to_string(), None, false),
            None => (format!("{}/{net}", self.path), None, false),
        }
    }
}
