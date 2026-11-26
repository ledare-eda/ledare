//! The cells of the blocks that a layout places, as a program that draws it
//! is given them (ledare/layout/child_cells.py, `ChildCells`, of cells given
//! by their module alone): each the library that a child's own layout drew,
//! from a source that a refusal names ("//blocks/inverter:inverter's
//! layout"), found by the module that it lays out, its library's top
//! (`of_module`), each refusal in the Python's words.
//!
//! A child is its library as decoded, and its bytes, as `ChildCell.of_library`
//! held its message: its tree (`cell_tree`), which refuses what
//! `from_library` refused, is made when first asked (`Child::tree`), as the
//! Python made a child's cell when a row first placed it (`_made_of`), so
//! that a child that no row places, or whose cells are empty, is given as it
//! was.
//!
//! The Python's lookup by a generator's identity and its parameters, which
//! no program has, isn't here: a program finds a child by its module, as a
//! row of cells does (proposals/layout_in_rust.md, step 2).
//!
//! Two children are the same where their sources are and their libraries
//! are equal as messages, as Python's protobuf compares them: by their
//! libraries' key (`library_key`), which equal libraries share and no
//! others do, so that keeping one compares it with no other but one of its
//! key, where the Python compared it with each before it.

use cell_rust_proto::ledare::Library;
use cell_tree::{Refusal, Tree};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

mod library_key;

#[cfg(test)]
#[path = "child_cells_tests.rs"]
mod tests;

#[cfg(test)]
thread_local! {
    /// The keys compared with another on this thread, which a test counts.
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A library's key (`library_key`), shared by the indexes that hold it.
#[derive(Clone, Debug)]
struct Key(Arc<[u8]>);

impl PartialEq for Key {
    fn eq(&self, other: &Key) -> bool {
        #[cfg(test)]
        COMPARED.with(|compared| compared.set(compared.get() + 1));
        self.0 == other.0
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

/// A child's library: as decoded, with its bytes, until its tree is made;
/// its tree; or what refused it.
enum Cells {
    Read { library: Library, bytes: Vec<u8> },
    Made(Tree),
    Refused(Refusal),
}

/// A child's cells: the library that its own layout drew, and what drew
/// them, which a refusal names.
pub struct Child {
    /// The source, as the bytes of Python's str of it, which may be of no
    /// UTF-8, as an argument of no UTF-8 is to Python.
    source: Vec<u8>,
    top: String,
    pdk: String,
    /// Its library's key, None for one that equals no other.
    key: Option<Key>,
    cells: Cells,
}

impl Child {
    /// The cells of `library`, decoded of `bytes` (`Tree::decoded`), from
    /// `source`, the bytes of its text.
    pub fn new(library: Library, bytes: Vec<u8>, source: Vec<u8>) -> Child {
        use buffa::Message;
        let key = library_key::key(library_key::Schema::cells(), &library.encode_to_vec())
            .map(|key| Key(key.into()));
        Child {
            source,
            top: library.top.clone(),
            pdk: library.pdk.clone(),
            key,
            cells: Cells::Read { library, bytes },
        }
    }

    /// What drew the cells, as the Python printed it.
    pub fn source(&self) -> String {
        python_text::printed(&self.source)
    }

    /// The module that the library lays out, its top.
    pub fn top(&self) -> &str {
        &self.top
    }

    /// The PDK that the library is drawn on.
    pub fn pdk(&self) -> &str {
        &self.pdk
    }

    /// The library, as decoded, which a placement's request carries; None
    /// where its tree was refused, which keeps no library.
    pub fn library(&self) -> Option<&Library> {
        match &self.cells {
            Cells::Read { library, .. } => Some(library),
            Cells::Made(tree) => Some(tree.library()),
            Cells::Refused(_) => None,
        }
    }

    /// The tree of the library, made the first time it is asked: refused as
    /// `from_library` refused the library.
    pub fn tree(&mut self) -> Result<&Tree, Refusal> {
        if matches!(self.cells, Cells::Read { .. }) {
            let read = std::mem::replace(&mut self.cells, Cells::Refused(Refusal::Decode));
            if let Cells::Read { library, bytes } = read {
                self.cells = match Tree::of(library, bytes) {
                    Ok(tree) => Cells::Made(tree),
                    Err(refusal) => Cells::Refused(refusal),
                };
            }
        }
        match &self.cells {
            Cells::Made(tree) => Ok(tree),
            Cells::Refused(refusal) => Err(refusal.clone()),
            Cells::Read { .. } => Err(Refusal::Decode),
        }
    }
}

/// The cells given of a layout's children (`ChildCells`): each once, two of
/// one source and equal libraries one child, in the order given, as the
/// Python kept those given by their module alone (`child not in
/// self._modular`).
pub struct Children {
    children: Vec<Child>,
    /// The children of each module, by their library's top, each of a
    /// library unlike those before it, in their order, as `of_module`
    /// found them.
    modules: HashMap<String, Vec<usize>>,
}

impl Children {
    /// The children given, `given`, each once.
    pub fn new(given: impl IntoIterator<Item = Child>) -> Children {
        let mut children: Vec<Child> = Vec::new();
        // The children kept, by their sources and their libraries' keys;
        // and the libraries kept, by their keys, whose first child
        // `of_module` finds.
        let mut kept: HashSet<(Vec<u8>, Key)> = HashSet::new();
        let mut libraries: HashSet<Key> = HashSet::new();
        let mut modules: HashMap<String, Vec<usize>> = HashMap::new();
        for child in given {
            let at = children.len();
            match &child.key {
                Some(key) => {
                    if !kept.insert((child.source.clone(), key.clone())) {
                        continue;
                    }
                    if libraries.insert(key.clone()) {
                        modules.entry(child.top.clone()).or_default().push(at);
                    }
                }
                // A library that equals no other, nor itself again.
                None => modules.entry(child.top.clone()).or_default().push(at),
            }
            children.push(child);
        }
        Children { children, modules }
    }

    /// The children, each once, in the order given.
    pub fn iter(&self) -> impl Iterator<Item = &Child> {
        self.children.iter()
    }

    pub fn len(&self) -> usize {
        self.children.len()
    }

    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }

    /// The child at `at`, of `of_module`'s.
    pub fn child(&self, at: usize) -> &Child {
        &self.children[at]
    }

    /// The tree of the child at `at`, of `of_module`'s, made the first time
    /// it is asked (`Child::tree`).
    pub fn tree(&mut self, at: usize) -> Result<&Tree, Refusal> {
        self.children[at].tree()
    }

    /// The tree of the child at `at` where `tree` has made it, so that a
    /// caller that made each tree that it needs reads them all at once.
    pub fn made(&self, at: usize) -> Option<&Tree> {
        match &self.children[at].cells {
            Cells::Made(tree) => Some(tree),
            _ => None,
        }
    }

    /// Where the cells given of instance `name`'s module, `module`, on the
    /// PDK named `pdk`, stand among the children, found by the module's
    /// name, their library's top, as a row of cells finds them
    /// (`ChildCells.of_module`): refused, in the Python's LayoutError's
    /// words, where none are given, where two given differ, as a layout
    /// holds one cell of a name, or where they are drawn on another PDK.
    pub fn of_module(&self, name: &str, module: &str, pdk: &str) -> Result<usize, String> {
        let found = self.modules.get(module).map_or(&[][..], Vec::as_slice);
        let Some(&first) = found.first() else {
            return Err(format!(
                "{name}: no cells of its module, {module}, are given. A layout places a block as \
                 the cell that the block's own layout drew, given to it as data, found by its \
                 module's name in a row of cells: name the block's target in the parent's \
                 `children` (ledare_block), whose layout's cells the build then gives the \
                 parent's layout"
            ));
        };
        if found.len() > 1 {
            let sources: Vec<String> = found.iter().map(|&at| self.children[at].source()).collect();
            return Err(format!(
                "{name}: the cells given of its module, {module}, differ, from {}, and a layout \
                 holds one cell of a name: two different cells are named {module}",
                sources.join(" and from ")
            ));
        }
        let child = &self.children[first];
        if child.pdk != pdk {
            return Err(format!(
                "{name} ({module}): the cells given of it, from {}, are drawn on {}, not on \
                 {pdk}",
                child.source(),
                child.pdk
            ));
        }
        Ok(first)
    }
}
