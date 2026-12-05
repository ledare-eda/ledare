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

use std::sync::Arc;

use buffa::{Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use ledare_literals::quoted;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows as message;
use rows_placing::{Carried, Failed, Form, Inputs, Placement, placement};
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
    let mut cells: Vec<Library> = Vec::new();
    for given in source.cells() {
        cells.push(decoded(&given?)?);
    }
    let part: Option<Part> = source.part()?.as_ref().map(decoded).transpose()?;
    // The subcells' parts and cells, which the placement places as the
    // declarations say, refusing a paired subcell turned a quarter
    // (`instances::PAIRED_TURN`).
    let subcells = subcells(source.subcells(), part.as_ref())?;
    let package: Package = decoded(&source.circuit()?)?;
    let rules: Pdk = decoded(&source.pdk_descriptor()?)?;
    let tech = Tech::new(rules).map_err(Failure::Rules)?;
    Ok(placement(
        &Inputs {
            block: source.block(),
            parameters: &parameters,
            package: &package,
            tech: &tech,
            declarations: &decoded(&source.declarations()?)?,
            statements: &decoded(&source.statements()?)?,
            part: part.as_ref(),
            form: source.form(),
        },
        Carried {
            cells,
            modules: true,
            subcells,
        },
    )?)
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
        found.push(message::Subcell {
            part: MessageField::some(callee),
            cells: MessageField::some(library),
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
