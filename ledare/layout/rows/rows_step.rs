// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The build's rows step, of its inputs as their bytes (place_rows.rs's
//! `main` reads them from its files and directories; the rows' extension
//! gives a drawer's, placement_extension.rs's `placed_rows`): the
//! parameters' header, decoded by the descriptors of the block's protos,
//! the children's cells, a subcell's part, the subcells that the rows of
//! cells place, sorted and held to the part's callees, the circuit, the
//! PDK's rules and the rows' declarations and statements, read in that
//! order, as place_rows read them, each child's cells and each subcell
//! read and decoded in its turn; and the rows placed by
//! `rows_placing::placement`, as the drawing program places them again,
//! which each caller writes what it asks for of ([`placed`], [`rows`]). A
//! failure is rows_placing's `Failed`, or the PDK's rules that make no
//! `Tech` ([`Failure`]), which place_rows says, and the drawer reads in its
//! parts, each of its kind ([`parts`]), never of its words. One
//! implementation of the
//! step, so that a drawer in a tool's or a test's process places the rows
//! as the build does, and neither path can drift from the other
//! (proposals/done/layout_in_rust.md, step 8d).

use std::collections::HashMap;
use std::sync::Arc;

use buffa::{Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use child_cells::{Child, ChildBinding, Children};
use circuit_rust_proto::ledare::{Module, Package, module};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use ledare_literals::quoted;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use physical_interface_rust_proto::ledare::{ExpectedInterfaceIdentity, PhysicalInterface};
use placement_rust_proto::ledare::rows as message;
use rows::declarations::{instances_repr, located};
use rows::messages::native_of;
use rows::native::Native;
use rows_placing::{Carried, Failed, Form, Inputs, Placement, place, placement, read};
use stated_parameters::message_of;
use tech::Tech;

#[cfg(test)]
#[path = "rows_step_tests.rs"]
mod tests;

/// An input's bytes, and the name that a failure to read it names: its
/// path, as place_rows was given it, or what it is of a drawer's.
pub struct Named {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// A subcell that the rows of cells place: its part and the cells that its
/// own drawing drew, each as read, which the step decodes in its turn, its
/// part first; and, where it came by the directory of the block's subcells
/// (`--subcells`), that directory's path and name, which its part is named
/// after.
pub struct Called {
    pub at: Option<(String, String)>,
    pub part: Result<Named, Failed>,
    pub cells: Result<Named, Failed>,
    pub interface: Option<Result<Named, Failed>>,
}

/// Field-keyed metadata accompanying one child's cells entry in
/// [`Source::child_bindings`].
pub struct ChildBindingSpec {
    pub field: String,
    pub target_label: String,
    pub interface: Option<Result<Named, Failed>>,
    pub expected_identity: Option<Result<Named, Failed>>,
}

/// The step's inputs, each read where the step reads it, so that what
/// doesn't read fails in its turn, as place_rows' did: what declares the
/// rows, the block's label, which refusals name, and each input.
pub trait Source {
    fn form(&self) -> Form;
    fn block(&self) -> &str;
    /// The parameters' text, of which the step reads its header.
    fn parameters_text(&self) -> Result<Named, Failed>;
    fn descriptors(&self) -> Result<Named, Failed>;
    fn parameters(&self) -> Result<Named, Failed>;
    /// The children's cells, a `Library` each, in the order given, each
    /// read as the step comes to it.
    fn cells(&self) -> Box<dyn Iterator<Item = Result<Named, Failed>> + '_>;
    /// A subcell's part, where the rows are a subcell's.
    fn part(&self) -> Result<Option<Named>, Failed>;
    /// The subcells that the rows of cells place, in any order, each read
    /// as the step comes to it.
    fn subcells(&self) -> Box<dyn Iterator<Item = Result<Called, Failed>> + '_>;
    fn circuit(&self) -> Result<Named, Failed>;
    /// Optional schematic instance-to-field bindings (`SchematicBindings`).
    fn bindings(&self) -> Result<Option<Named>, Failed> {
        Ok(None)
    }
    /// Optional field-keyed child bindings, 1-to-1 with [`Source::cells`] when
    /// non-empty.
    fn child_bindings(&self) -> Box<dyn Iterator<Item = Result<ChildBindingSpec, Failed>> + '_> {
        Box::new(std::iter::empty())
    }
    fn pdk_descriptor(&self) -> Result<Named, Failed>;
    fn declarations(&self) -> Result<Named, Failed>;
    fn statements(&self) -> Result<Named, Failed>;
}

/// Why the step can't place the rows: rows_placing's failure; or the PDK's
/// rules, which make no `Tech` (`Tech::new`'s error), which place_rows says
/// as an input that doesn't read, as it did ([`Failure::failed`]), and a
/// drawer raises as the Python's `Layout` raised it of its `Tech`
/// ([`parts`]).
#[derive(Debug, PartialEq)]
pub enum Failure {
    Placing(Failed),
    Rules(tech::Error),
}

impl From<Failed> for Failure {
    fn from(failed: Failed) -> Failure {
        Failure::Placing(failed)
    }
}

impl Failure {
    /// The failure as place_rows says it: rows_placing's own, or the PDK's
    /// rules as an input that doesn't read, in the words that it said them.
    pub fn failed(self) -> Failed {
        match self {
            Failure::Placing(failed) => failed,
            Failure::Rules(error) => Failed::Unreadable(format!("the PDK's rules: {error:?}")),
        }
    }
}

/// The rows that `source` declares, placed as the drawing step places them
/// again, the subcells sorted by name and a subcell's held to its part's
/// callees: the placement, its result and its request, which each caller
/// writes what it asks for of; or why they can't be.
pub fn placed(source: &dyn Source) -> Result<Placement, Failure> {
    let text = source.parameters_text()?;
    let words = String::from_utf8(text.bytes)
        .map_err(|e| Failed::Unreadable(format!("{}: {e}", text.name)))?;
    let message = message_of(&words, &text.name).map_err(Failed::Refused)?;
    let descriptors = source.descriptors()?;
    let pool = DescriptorPool::decode_with_options(&descriptors.bytes, &build_decode::options())
        .map_err(|e| Failed::Unreadable(format!("{}: {e}", descriptors.name)))?;
    let Some(mut parameters) = DynamicMessage::new_by_name(Arc::new(pool), &message) else {
        return Err(
            Failed::Refused(format!("{} has no message {message}", descriptors.name)).into(),
        );
    };
    let given = source.parameters()?;
    parameters
        .merge_with_options(&given.bytes, &build_decode::options())
        .map_err(|e| Failed::Unreadable(format!("{}: {e}", given.name)))?;
    let mut raw_cells: Vec<(Named, Library)> = Vec::new();
    for given in source.cells() {
        let named = given?;
        let library: Library = decoded(&named)?;
        raw_cells.push((named, library));
    }
    let mut binding_specs: Vec<ChildBindingSpec> = Vec::new();
    for spec in source.child_bindings() {
        binding_specs.push(spec?);
    }
    if !binding_specs.is_empty() && binding_specs.len() != raw_cells.len() {
        return Err(Failed::Unreadable(format!(
            "child bindings count ({}) does not match child cells count ({})",
            binding_specs.len(),
            raw_cells.len()
        ))
        .into());
    }
    let part: Option<Part> = source.part()?.as_ref().map(decoded).transpose()?;
    // The subcells' parts and cells, which the placement places as the
    // declarations say, refusing a paired subcell turned a quarter
    // (`instances::PAIRED_TURN`).
    let subcells = subcells(source.subcells(), part.as_ref())?;
    let package: Package = decoded(&source.circuit()?)?;
    let bindings: Option<SchematicBindings> =
        source.bindings()?.as_ref().map(decoded).transpose()?;
    let pdk_named = source.pdk_descriptor()?;
    let rules: Pdk = decoded(&pdk_named)?;
    let tech = Tech::new(rules).map_err(Failure::Rules)?;
    let declarations: message::Declarations = decoded(&source.declarations()?)?;
    let statements = decoded(&source.statements()?)?;
    let inputs = Inputs {
        block: source.block(),
        parameters: &parameters,
        package: &package,
        tech: &tech,
        declarations: &declarations,
        statements: &statements,
        part: part.as_ref(),
        form: source.form(),
    };
    if bindings.is_none() && binding_specs.is_empty() {
        let cells = raw_cells.into_iter().map(|(_, lib)| lib).collect();
        return Ok(placement(
            &inputs,
            Carried {
                cells,
                modules: true,
                subcells,
                child_interfaces: Vec::new(),
            },
        )?);
    }
    let pdk_rules_digest =
        physical_interface::validate_pdk_descriptor(&pdk_named.bytes, tech.name())
            .map_err(|e| Failed::Refused(e.to_string()))?;
    let mut children = build_children(raw_cells, binding_specs)?;
    children.set_pdk_rules_digest(pdk_rules_digest);
    let read_rows = read(&inputs)?;
    let (cells, child_interfaces) = resolve_carried_cells(
        &read_rows.declarations,
        &package,
        bindings.as_ref(),
        &mut children,
        &tech.pdk().name,
    )?;
    Ok(place(
        &inputs,
        read_rows,
        Carried {
            cells,
            modules: true,
            subcells,
            child_interfaces,
        },
    )?)
}

/// Builds a [`Children`] lookup table from the raw child cell libraries and
/// their 1-to-1 [`ChildBindingSpec`] metadata (if supplied).
fn build_children(
    raw_cells: Vec<(Named, Library)>,
    binding_specs: Vec<ChildBindingSpec>,
) -> Result<Children, Failed> {
    if binding_specs.is_empty() {
        let entries = raw_cells
            .into_iter()
            .map(|(named, library)| Child::new(library, named.bytes, named.name));
        return Ok(Children::new(entries));
    }
    let mut entries = Vec::with_capacity(raw_cells.len());
    for ((named, library), spec) in raw_cells.into_iter().zip(binding_specs) {
        let label = if spec.target_label.is_empty() {
            named.name
        } else {
            format!("{}'s layout", spec.target_label)
        };
        if spec.field.is_empty() && spec.interface.is_none() && spec.expected_identity.is_none() {
            entries.push(Child::new(library, named.bytes, label));
            continue;
        }
        let interface: Option<PhysicalInterface> = spec
            .interface
            .transpose()?
            .as_ref()
            .map(decoded)
            .transpose()?;
        let expected: Option<ExpectedInterfaceIdentity> = spec
            .expected_identity
            .transpose()?
            .as_ref()
            .map(decoded)
            .transpose()?;
        entries.push(Child::with_binding(
            library,
            named.bytes,
            label,
            ChildBinding {
                field: spec.field,
                target_label: spec.target_label,
                interface,
                expected,
            },
        ));
    }
    Ok(Children::new(entries))
}

/// Resolves every placed child instance in `declarations` through `bindings`
/// (`SchematicBindings.instances -> child_field -> Children::of_field`),
/// checking PDK, module, target label, and checked physical interfaces, and
/// returns the deduplicated `Library` list carried into `rows_placing::place`.
fn resolve_carried_cells(
    declarations: &message::Declarations,
    package: &Package,
    bindings: Option<&SchematicBindings>,
    children: &mut Children,
    pdk: &str,
) -> Result<(Vec<Library>, Vec<message::ChildInterface>), Failed> {
    let Some(top_module): Option<&Module> = package.modules.iter().find(|m| m.name == package.top)
    else {
        return Ok((Vec::new(), Vec::new()));
    };
    let name = top_module.name.as_str();
    let modules: HashMap<&str, &str> = match &top_module.body {
        Some(module::Body::Netlist(netlist)) => netlist
            .instances
            .iter()
            .map(|i| (i.name.as_str(), i.module.as_str()))
            .collect(),
        _ => HashMap::new(),
    };
    let mut found: Vec<(String, usize)> = Vec::new();
    for row in declarations.frames.iter().flat_map(|frame| &frame.rows) {
        let Native::Instances(insts) = native_of(row) else {
            continue;
        };
        for instance in insts.names() {
            let Some(&of) = modules.get(instance.as_str()) else {
                continue;
            };
            let resolved =
                resolve_instance(&instance, of, pdk, bindings, children).map_err(|error| {
                    Failed::Refused(format!(
                        "{name}: {}",
                        located(
                            &insts.source,
                            &format!("{}: {error}", instances_repr(&insts))
                        )
                    ))
                })?;
            match found.iter_mut().find(|(n, _)| *n == instance) {
                Some(entry) => entry.1 = resolved,
                None => found.push((instance, resolved)),
            }
        }
    }
    let mut tops: Vec<(&str, &str, &Library)> = Vec::new();
    let mut cells = Vec::new();
    let mut child_interfaces = Vec::new();
    for (instance, at) in &found {
        let child = children.child(*at);
        let Some(library) = child.library() else {
            return Err(Failed::Unreadable(format!(
                "{}: its cells were refused",
                child.source()
            )));
        };
        if let Some(iface) = child.interface()
            && !iface.identity.as_option().is_none_or(|id| id.unchecked)
        {
            child_interfaces.push(message::ChildInterface {
                instance: instance.clone(),
                interface: MessageField::some(iface.clone()),
                ..Default::default()
            });
        }
        if let Some(&(_, prev_label, prev_lib)) = tops.iter().find(|(t, _, _)| *t == child.top()) {
            if prev_lib != library {
                return Err(Failed::Refused(format!(
                    "{name}: {instance}: the cells given of its module, {}, differ, from \
                     {prev_label} and from {}, and a layout holds one cell of a name: two \
                     different cells are named {}",
                    child.top(),
                    child.label(),
                    child.top()
                )));
            }
            continue;
        }
        tops.push((child.top(), child.label(), library));
        cells.push(library.clone());
    }
    child_interfaces.sort_by(|a, b| a.instance.cmp(&b.instance));
    Ok((cells, child_interfaces))
}

fn resolve_instance(
    instance: &str,
    module: &str,
    pdk: &str,
    bindings: Option<&SchematicBindings>,
    children: &mut Children,
) -> Result<usize, String> {
    if let Some(bindings) = bindings {
        let Some(ib) = bindings.instances.iter().find(|ib| ib.name == instance) else {
            return Err(format!(
                "{instance} ({module}): schematic bindings do not declare an instance entry for \
                 `{instance}`"
            ));
        };
        if children.has_field_bindings() && !ib.child_field.is_empty() {
            return children.of_field(instance, &ib.child_field, module, pdk);
        }
    }
    children.of_module(instance, module, pdk)
}

/// The bytes of the `ledare.rows.Rows` that `placement` placed, as
/// place_rows writes them (`--output`), empty where it places none.
pub fn rows(placement: &Placement) -> Vec<u8> {
    placement
        .placed
        .rows
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default()
}

/// The subcells `given`, each its part and its cells, read and decoded in
/// its turn, its part first, sorted by name, as
/// the request carries them (`PlaceRequest.subcells`): each that came by the
/// block's directory with its part named after its directory; and, of a
/// subcell's rows, of `part`, each that its part names (`Part.subcells`),
/// once, and no other, as `stick_declarations` wrote them, a level below
/// its own.
fn subcells(
    given: impl Iterator<Item = Result<Called, Failed>>,
    part: Option<&Part>,
) -> Result<Vec<message::Subcell>, Failed> {
    let mut found = Vec::new();
    for called in given {
        let called = called?;
        let callee: Part = decoded(&called.part?)?;
        if let Some((path, name)) = &called.at
            && callee.name != *name
        {
            return Err(Failed::Unreadable(format!(
                "{path}: the part of {}, in {name}'s directory",
                quoted(&callee.name)
            )));
        }
        let library: Library = decoded(&called.cells?)?;
        let interface: Option<PhysicalInterface> = match called.interface {
            Some(res) => {
                let named = res?;
                if named.bytes.is_empty() {
                    None
                } else {
                    Some(decoded(&named)?)
                }
            }
            None => None,
        };
        found.push(message::Subcell {
            part: MessageField::some(callee),
            cells: MessageField::some(library),
            interface: match interface {
                Some(iface) => MessageField::some(iface),
                None => MessageField::default(),
            },
            ..Default::default()
        });
    }
    let name = |s: &message::Subcell| {
        s.part
            .as_option()
            .map(|p| p.name.clone())
            .unwrap_or_default()
    };
    found.sort_by_key(name);
    if let Some(part) = part {
        let given: Vec<String> = found.iter().map(name).collect();
        if given != part.subcells {
            return Err(Failed::Unreadable(format!(
                "the subcell {} calls {:?}, whose parts and cells are given a --callee each, but \
                 those given are of {given:?}",
                part.name, part.subcells
            )));
        }
    }
    Ok(found)
}

/// Why the rows can't be placed, each part apart, as the Python's
/// `place` in its drawing, or a script's `placed`, raised it, of its kind.
#[derive(Debug, PartialEq, Eq)]
pub enum Parts {
    /// The rows themselves (`Failed::Unplaced`): their own words and the
    /// subcell whose rows they are, by its def's or its function's name,
    /// empty for the block's: of a diagram a DiagramError at the stage
    /// "placement", of a script a LayoutError of its opening and the words.
    Unplaced {
        diagnostics: String,
        subcell: String,
    },
    /// Any other refusal, raised before the rows were placed: its class,
    /// "LayoutError" (`Failed::Refused`, or the PDK's rules that make no
    /// `Tech`, a TechError's words, as the Python's `Layout` raised it of its
    /// `Tech`), or a ValueError's own, "ValueError" or "TechError"
    /// (`Failed::RefusedAs`), and its words.
    Refused(&'static str, String),
    /// An error of another of Python's classes, which the Python's step
    /// raised as no refusal: its class and its words.
    Raised(&'static str, String),
    /// An input that doesn't read: a fault of Ledare's, its words.
    Unread(String),
}

/// `failure`'s parts, of its kind: of the PDK's rules that make no `Tech`,
/// a TechError's words as a LayoutError, as the Python's `Layout` raised
/// it of its `Tech`, and an error of another class as itself.
pub fn parts(failure: Failure) -> Parts {
    let failed = match failure {
        Failure::Rules(error) => {
            return match error.class() {
                tech::Class::TechError => Parts::Refused("LayoutError", error.to_string()),
                class => Parts::Raised(class.name(), error.to_string()),
            };
        }
        Failure::Placing(failed) => failed,
    };
    match failed {
        Failed::Unplaced(found) => Parts::Unplaced {
            diagnostics: found.words,
            subcell: found.subcell.unwrap_or_default(),
        },
        Failed::Refused(words) => Parts::Refused("LayoutError", words),
        Failed::RefusedAs(class, words) => Parts::Refused(class, words),
        Failed::Raised(class, words) => Parts::Raised(class, words),
        Failed::Unreadable(words) => Parts::Unread(words),
    }
}

/// The message of `given`'s bytes, which its name names where they don't
/// decode, to no limit of buffa's (`build_decode`), as the build wrote it.
fn decoded<M: Message + Default>(given: &Named) -> Result<M, Failed> {
    build_decode::decode(&given.bytes)
        .map_err(|e| Failed::Unreadable(format!("{}: {e}", given.name)))
}
