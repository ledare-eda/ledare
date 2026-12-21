// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cells of the blocks that a layout places, as a program that draws it
//! is given them (ledare/layout/child_cells.py, `ChildCells`, of cells given
//! by their module alone or bound by schematic child field and canonical target
//! label): each the library that a child's own layout drew, from a source that
//! a refusal names ("//blocks/inverter:inverter's layout"), found either by its
//! schematic child field (`of_field`) or by the module that it lays out
//! (`of_module`), each legacy refusal in the Python's words.
//!
//! A child is its library as decoded, and its bytes, as `ChildCell.of_library`
//! held its message: its tree (`cell_tree`), which refuses what `from_library`
//! refused, is made when first asked (`Child::tree` / `Children::tree`), and
//! shared across distinct field/target bindings whose libraries have identical
//! keys (`library_key`), so byte-identical libraries are parsed once while
//! retaining distinct `(field, target_label, PhysicalInterface)` bindings even
//! when two child variants draw identical cells with different policies.
//!
//! Two unqualified children are the same where their sources are and their
//! libraries are equal as messages, as Python's protobuf compares them: by
//! their libraries' key (`library_key`), which equal libraries share and no
//! others do, so that keeping one compares it with no other but one of its
//! key, where the Python compared it with each before it.

use buffa::Message;
use cell_rust_proto::ledare::Library;
use cell_tree::{Refusal, Tree};
use physical_interface_rust_proto::ledare::{ExpectedInterfaceIdentity, PhysicalInterface};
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

/// Explicit schematic child-field and canonical target binding carried with a
/// child's cells, alongside its optional resolved [`PhysicalInterface`] and
/// producer-supplied [`ExpectedInterfaceIdentity`].
#[derive(Clone, Debug)]
pub struct ChildBinding {
    pub field: String,
    pub target_label: String,
    pub interface: Option<PhysicalInterface>,
    pub expected: Option<ExpectedInterfaceIdentity>,
}

/// A child's library: as decoded, with its bytes, until its tree is made;
/// its tree; or what refused it.
enum Cells {
    Read {
        library: Arc<Library>,
        bytes: Vec<u8>,
    },
    Made(Tree),
    Refused(Refusal),
}

impl Cells {
    fn make_tree(&mut self) -> Result<&Tree, Refusal> {
        if matches!(self, Cells::Read { .. }) {
            let read = std::mem::replace(self, Cells::Refused(Refusal::Decode));
            if let Cells::Read { library, bytes } = read {
                let owned = Arc::try_unwrap(library).unwrap_or_else(|arc| (*arc).clone());
                *self = match Tree::of(owned, bytes) {
                    Ok(tree) => Cells::Made(tree),
                    Err(refusal) => Cells::Refused(refusal),
                };
            }
        }
        match self {
            Cells::Made(tree) => Ok(tree),
            Cells::Refused(refusal) => Err(refusal.clone()),
            Cells::Read { .. } => Err(Refusal::Decode),
        }
    }
}

/// A child's cells: the library that its own layout drew, what drew them
/// (which a refusal names), and optional field/target/interface binding.
pub struct Child {
    /// What drew the cells (UTF-8, validated at input).
    source: String,
    top: String,
    pdk: String,
    /// Its library's key, None for one that equals no other.
    key: Option<Key>,
    /// Optional explicit field, canonical target label, interface & expectation.
    binding: Option<ChildBinding>,
    /// Cached library reference for `&self` inspection; cleared if tree build fails.
    library: Option<Arc<Library>>,
    /// Standalone cell storage (moved into `Children`'s shared pool when inserted).
    cells: Option<Cells>,
}

impl Child {
    /// The cells of `library`, decoded of `bytes` (`Tree::decoded`), from
    /// `source`.
    pub fn new(library: Library, bytes: Vec<u8>, source: String) -> Child {
        Child::build(library, bytes, source, None)
    }

    /// The cells of `library` with an explicit field/target/interface
    /// [`ChildBinding`].
    pub fn with_binding(
        library: Library,
        bytes: Vec<u8>,
        source: String,
        binding: ChildBinding,
    ) -> Child {
        Child::build(library, bytes, source, Some(binding))
    }

    fn build(
        library: Library,
        bytes: Vec<u8>,
        source: String,
        binding: Option<ChildBinding>,
    ) -> Child {
        let key = library_key::key(library_key::Schema::cells(), &library.encode_to_vec())
            .map(|key| Key(key.into()));
        let top = library.top.clone();
        let pdk = library.pdk.clone();
        let shared = Arc::new(library);
        Child {
            source,
            top,
            pdk,
            key,
            binding,
            library: Some(Arc::clone(&shared)),
            cells: Some(Cells::Read {
                library: shared,
                bytes,
            }),
        }
    }

    /// What drew the cells.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Canonical target label if bound, otherwise `source`.
    pub fn label(&self) -> &str {
        self.binding
            .as_ref()
            .filter(|b| !b.target_label.is_empty())
            .map(|b| b.target_label.as_str())
            .unwrap_or(&self.source)
    }

    /// Optional field/target/interface binding of this child.
    pub fn binding(&self) -> Option<&ChildBinding> {
        self.binding.as_ref()
    }

    /// Optional resolved physical interface of this child.
    pub fn interface(&self) -> Option<&PhysicalInterface> {
        self.binding.as_ref().and_then(|b| b.interface.as_ref())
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
        self.library.as_deref()
    }

    /// The tree of the library, made the first time it is asked: refused as
    /// `from_library` refused the library.
    pub fn tree(&mut self) -> Result<&Tree, Refusal> {
        let Some(cells) = self.cells.as_mut() else {
            return Err(Refusal::Decode);
        };
        let res = cells.make_tree();
        if res.is_err() {
            self.library = None;
        }
        res
    }
}

/// The cells given of a layout's children (`ChildCells`): each once, sharing
/// parsed [`Tree`] geometry for byte-identical libraries while keeping distinct
/// field/target/interface bindings separate even when their libraries are
/// identical.
pub struct Children {
    children: Vec<Child>,
    /// Shared parsed tree slots (one per distinct library `Key`, or per
    /// unkeyable child).
    trees: Vec<Cells>,
    /// Maps each index in `children` to its shared slot in `trees`.
    slots: Vec<usize>,
    /// The children of each module, by their library's top, each of a distinct
    /// library key or distinct interface binding, in insertion order.
    modules: HashMap<String, Vec<usize>>,
    /// All children of each module that carry an explicit `PhysicalInterface`
    /// (or sit alongside one), for semantic ambiguity detection in `of_module`.
    module_candidates: HashMap<String, Vec<usize>>,
    /// Children indexed by their schematic parameter `field`.
    by_field: HashMap<String, Vec<usize>>,
    /// Optional SHA-256 hex digest of the active PDK descriptor; when set,
    /// checked child interfaces must match this `pdk_rules_digest`.
    pdk_rules_digest: Option<String>,
}

impl Children {
    /// The children given, `given`, deduplicating identical unqualified
    /// entries while preserving distinct `(field, target_label, interface)`
    /// bindings and sharing parsed [`Tree`] slots across byte-identical
    /// libraries.
    pub fn new(given: impl IntoIterator<Item = Child>) -> Children {
        let mut children: Vec<Child> = Vec::new();
        let mut trees: Vec<Cells> = Vec::new();
        let mut slots: Vec<usize> = Vec::new();
        // Unqualified deduplication key: (source, library_key).
        let mut kept_unqualified: HashSet<(String, Key)> = HashSet::new();
        // Bound deduplication key:
        // `(field, checked_target_label, library_key, canonical_interface_key, expected_bytes)`.
        // Canonical interface bytes (tagged with whether canonicalization
        // succeeded) are used so equivalent region subdivisions on identical
        // `(field, target_label, expected)` deduplicate consistently with
        // Python `ChildCells`, while full serialized expectation bytes ensure
        // differing expectation fields or missing expectations never collapse
        // before validation. Diagnostic `source` (and legacy `target_label`
        // when neither interface nor expectation is attached) is excluded so
        // identical legacy libraries on the same field deduplicate consistently
        // with Python `ChildCells` and `children_digest`.
        type BoundKey = (
            String,
            Option<String>,
            Key,
            Option<(bool, Vec<u8>)>,
            Option<Vec<u8>>,
        );
        let mut kept_bound: HashSet<BoundKey> = HashSet::new();
        // Shared tree pool keyed by library `Key` (also tracks first child seen
        // per library key so legacy `of_module` keeps one entry per distinct library).
        let mut libraries: HashMap<Key, usize> = HashMap::new();
        let mut modules: HashMap<String, Vec<usize>> = HashMap::new();
        let mut module_candidates: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_field: HashMap<String, Vec<usize>> = HashMap::new();

        for mut child in given {
            let at = children.len();
            let slot = match (&child.binding, &child.key) {
                (None, Some(key)) => {
                    if !kept_unqualified.insert((child.source.clone(), key.clone())) {
                        continue;
                    }
                    if let Some(&existing_slot) = libraries.get(key) {
                        // Identical library from another source: shares tree
                        // slot, does not add another library to `modules`.
                        existing_slot
                    } else {
                        let new_slot = trees.len();
                        trees.push(child.cells.take().expect("child cells present"));
                        libraries.insert(key.clone(), new_slot);
                        modules.entry(child.top.clone()).or_default().push(at);
                        new_slot
                    }
                }
                (Some(binding), Some(key)) => {
                    let iface_key = binding.interface.as_ref().map(|iface| {
                        match physical_interface::canonical_bytes(iface) {
                            Ok(canon) => (true, canon),
                            Err(_) => (false, iface.encode_to_vec()),
                        }
                    });
                    let exp_bytes = binding.expected.as_ref().map(Message::encode_to_vec);
                    let checked_target = (iface_key.is_some() || exp_bytes.is_some())
                        .then(|| binding.target_label.clone());
                    if !kept_bound.insert((
                        binding.field.clone(),
                        checked_target,
                        key.clone(),
                        iface_key,
                        exp_bytes,
                    )) {
                        continue;
                    }
                    if let Some(&existing_slot) = libraries.get(key) {
                        existing_slot
                    } else {
                        let new_slot = trees.len();
                        trees.push(child.cells.take().expect("child cells present"));
                        libraries.insert(key.clone(), new_slot);
                        modules.entry(child.top.clone()).or_default().push(at);
                        new_slot
                    }
                }
                // A library that equals no other, nor itself again.
                (_, None) => {
                    let new_slot = trees.len();
                    trees.push(child.cells.take().expect("child cells present"));
                    modules.entry(child.top.clone()).or_default().push(at);
                    new_slot
                }
            };
            // Drop per-child raw bytes once its library shares an existing slot.
            child.cells = None;
            if let Some(binding) = &child.binding
                && !binding.field.is_empty()
            {
                by_field.entry(binding.field.clone()).or_default().push(at);
            }
            if child.binding.is_some() || module_candidates.contains_key(&child.top) {
                module_candidates
                    .entry(child.top.clone())
                    .or_default()
                    .push(at);
            }
            slots.push(slot);
            children.push(child);
        }

        // If any module gained a bound child AFTER an unqualified child of the
        // same module, ensure that unqualified child is also in
        // `module_candidates` so mixed bound/unbound ambiguity is detected.
        for (module, cands) in &mut module_candidates {
            if let Some(first_list) = modules.get(module) {
                for &idx in first_list {
                    if !cands.contains(&idx) {
                        cands.insert(0, idx);
                    }
                }
            }
        }

        Children {
            children,
            trees,
            slots,
            modules,
            module_candidates,
            by_field,
            pdk_rules_digest: None,
        }
    }

    /// Sets the active PDK descriptor digest (`pdk_rules_digest`) that checked
    /// child interfaces are held to during validation.
    pub fn set_pdk_rules_digest(&mut self, digest: String) {
        self.pdk_rules_digest = Some(digest);
    }

    /// Active PDK descriptor digest (`pdk_rules_digest`), if configured.
    pub fn pdk_rules_digest(&self) -> Option<&str> {
        self.pdk_rules_digest.as_deref()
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

    /// Whether any child carries an explicit schematic child-field binding.
    pub fn has_field_bindings(&self) -> bool {
        !self.by_field.is_empty()
    }

    /// The child at `at`, of `of_module`'s or `of_field`'s.
    pub fn child(&self, at: usize) -> &Child {
        &self.children[at]
    }

    /// The tree of the child at `at`, made the first time it is asked and
    /// shared across all bindings with byte-identical libraries.
    pub fn tree(&mut self, at: usize) -> Result<&Tree, Refusal> {
        let slot = self.slots[at];
        let res = self.trees[slot].make_tree();
        if res.is_err() {
            for (idx, &child_slot) in self.slots.iter().enumerate() {
                if child_slot == slot {
                    self.children[idx].library = None;
                }
            }
        }
        res
    }

    /// The tree of the child at `at` where `tree` has made it, so that a
    /// caller that made each tree that it needs reads them all at once.
    pub fn made(&self, at: usize) -> Option<&Tree> {
        let slot = self.slots[at];
        match &self.trees[slot] {
            Cells::Made(tree) => Some(tree),
            _ => None,
        }
    }

    /// Read-only lookup of the child index bound to schematic child `field`,
    /// returning an error naming competing target labels if `field` is unbound
    /// or ambiguously bound.
    pub fn binding_of_field(&self, instance: &str, field: &str) -> Result<usize, String> {
        let found = self.by_field.get(field).map_or(&[][..], Vec::as_slice);
        let Some(&first) = found.first() else {
            return Err(format!(
                "{instance}: no child binding is given for field `{field}`"
            ));
        };
        if found.len() > 1 {
            let labels: Vec<&str> = found.iter().map(|&at| self.children[at].label()).collect();
            return Err(format!(
                "{instance}: child field `{field}` has competing bindings from {}",
                labels.join(" and from ")
            ));
        }
        Ok(first)
    }

    /// Looks up the child bound to schematic parameter `field` for `instance`,
    /// validates PDK, module name, and — when a physical interface or expected
    /// identity is attached — runs strict [`physical_interface::validate_child_interface`]
    /// against the parsed shared [`Tree`].
    ///
    /// Rejects swapped contracts on identical geometry, stale fingerprints,
    /// wrong PDK, unchecked external GDS / legacy interfaces, and conflicting
    /// bindings on `field`.
    pub fn of_field(
        &mut self,
        instance: &str,
        field: &str,
        module: &str,
        pdk: &str,
    ) -> Result<usize, String> {
        let at = self.binding_of_field(instance, field)?;
        self.validate_binding(at, instance, module, pdk)?;
        Ok(at)
    }

    /// Validates the child at `at` for `instance`, `module`, and `pdk`,
    /// including strict checked-interface verification when interface or
    /// expected identity metadata is present.
    pub fn validate_binding(
        &mut self,
        at: usize,
        instance: &str,
        module: &str,
        pdk: &str,
    ) -> Result<(), String> {
        let label = self.children[at].label().to_string();
        let child_pdk = self.children[at].pdk.clone();
        let child_top = self.children[at].top.clone();
        if child_pdk != pdk {
            return Err(format!(
                "{instance} ({module}): the cells given of it, from {label}, are drawn on \
                 {child_pdk}, not on {pdk}"
            ));
        }
        if child_top != module {
            return Err(format!(
                "{instance}: the cells given from {label} are of {child_top}, not of {module}"
            ));
        }
        let binding = self.children[at].binding.clone();
        if let Some(binding) = binding {
            if !binding.target_label.is_empty() {
                if let Some(expected) = binding.expected.as_ref()
                    && expected.target_label != binding.target_label
                {
                    return Err(format!(
                        "{instance} ({label}): expected interface identity target_label {:?} does \
                         not match selected binding target_label {:?}",
                        expected.target_label, binding.target_label
                    ));
                }
                if let Some(iface) = binding.interface.as_ref()
                    && let Some(id) = iface.identity.as_option()
                    && id.target_label != binding.target_label
                {
                    return Err(format!(
                        "{instance} ({label}): physical interface target_label {:?} does not match \
                         selected binding target_label {:?}",
                        id.target_label, binding.target_label
                    ));
                }
            }
            match (binding.interface.as_ref(), binding.expected.as_ref()) {
                (Some(iface), Some(expected)) => {
                    let expected_pdk_digest = self.pdk_rules_digest.clone();
                    let tree = self
                        .tree(at)
                        .map_err(|e| format!("{instance} ({label}): {e}"))?;
                    physical_interface::validate_child_interface(
                        iface,
                        tree,
                        expected,
                        expected_pdk_digest.as_deref(),
                    )
                    .map_err(|e| format!("{instance} ({label}): {e}"))?;
                }
                (Some(_), None) => {
                    return Err(format!(
                        "{instance} ({label}): PhysicalInterface was provided without a \
                         producer-supplied ExpectedInterfaceIdentity"
                    ));
                }
                (None, Some(_)) => {
                    return Err(format!(
                        "{instance} ({label}): expected interface identity was provided without a \
                         PhysicalInterface"
                    ));
                }
                (None, None) => {}
            }
        }
        Ok(())
    }

    /// Read-only lookup of the child index for `module` on `pdk` (mirroring
    /// [`Children::binding_of_field`]), for callers that read already-validated
    /// placed cells with an immutable borrow.
    pub fn binding_of_module(&self, name: &str, module: &str, pdk: &str) -> Result<usize, String> {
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
            let sources: Vec<&str> = found.iter().map(|&at| self.children[at].source()).collect();
            return Err(format!(
                "{name}: the cells given of its module, {module}, differ, from {}, and a layout \
                 holds one cell of a name: two different cells are named {module}",
                sources.join(" and from ")
            ));
        }
        if let Some(candidates) = self.module_candidates.get(module)
            && candidates.len() > 1
        {
            self.check_public_agreement(name, module, candidates)?;
        }
        let child = &self.children[first];
        if child.pdk != pdk {
            return Err(format!(
                "{name} ({module}): the cells given of it, from {}, are drawn on {}, not on \
                 {pdk}",
                child.label(),
                child.pdk
            ));
        }
        Ok(first)
    }

    fn check_public_agreement(
        &self,
        name: &str,
        module: &str,
        candidates: &[usize],
    ) -> Result<(), String> {
        let mut baseline_idx: Option<usize> = None;
        let mut baseline_bytes: Option<Option<Vec<u8>>> = None;
        for &idx in candidates {
            let cand_bytes = match self.children[idx].interface() {
                Some(iface) => Some(
                    physical_interface::canonical_public_bytes(iface)
                        .map_err(|e| format!("{name} ({}): {e}", self.children[idx].label()))?,
                ),
                None => None,
            };
            match (&baseline_idx, &baseline_bytes) {
                (None, None) => {
                    baseline_idx = Some(idx);
                    baseline_bytes = Some(cand_bytes);
                }
                (Some(base), Some(base_bytes)) => {
                    if base_bytes != &cand_bytes {
                        return Err(format!(
                            "{name}: the physical interfaces given of its module, {module}, \
                             differ between {} and {}: bind by child field instead of unqualified \
                             module lookup",
                            self.children[*base].label(),
                            self.children[idx].label()
                        ));
                    }
                }
                _ => unreachable!(),
            }
        }
        Ok(())
    }

    /// Where the cells given of instance `name`'s module, `module`, on the
    /// PDK named `pdk`, stand among the children, found by the module's
    /// name, their library's top, as a row of cells finds them
    /// (the old `ChildCells.of_module`): refused, in the Python's LayoutError's
    /// words, where none are given, where two given differ, as a layout
    /// holds one cell of a name, or where they are drawn on another PDK.
    ///
    /// Validates every matching candidate via [`Children::validate_binding`]
    /// (checking PDK, module, target label, `(PhysicalInterface,
    /// ExpectedInterfaceIdentity)` pairing, checked interface contents, PDK
    /// rules digest, and `ExternalGds` refusal) and, when multiple bound
    /// candidates share the same module and byte-identical geometry, verifies
    /// via canonical public interface comparison that they agree on resolved
    /// public semantics; if not, refuses the unqualified lookup naming
    /// competing target labels.
    pub fn of_module(&mut self, name: &str, module: &str, pdk: &str) -> Result<usize, String> {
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
            let sources: Vec<&str> = found.iter().map(|&at| self.children[at].source()).collect();
            return Err(format!(
                "{name}: the cells given of its module, {module}, differ, from {}, and a layout \
                 holds one cell of a name: two different cells are named {module}",
                sources.join(" and from ")
            ));
        }
        let candidates: Vec<usize> = self
            .module_candidates
            .get(module)
            .cloned()
            .unwrap_or_else(|| vec![first]);
        for &idx in &candidates {
            self.validate_binding(idx, name, module, pdk)?;
        }
        if candidates.len() > 1 {
            self.check_public_agreement(name, module, &candidates)?;
        }
        Ok(first)
    }
}
