// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `Layout.state`'s check of statements against the layout that they are
//! stated of, which layout.py's `Layout.state` and `Snapshot.state` call
//! through `_core`, and a procedural layout's host at each statement's word
//! (proposals/done/procedural_layouts.md, "2b: `Layout.state`'s check"): what
//! layout.py's `_state_problem` and the helpers that only it called were,
//! and techniques.py's `cleared_rows`, which `uncleared_rows` calls too,
//! ported line by line, each with its Python's name without its leading
//! `_`, which each function's documentation names, its checks in the
//! Python's order, in its words. Python keeps no copy, and since
//! techniques.py's `cleared_rows` went, no Python calls it.
//!
//! [`state_problem`] takes what the Python read of the layout as data
//! ([`Layout`]): the circuit's package and module, the rules, whether the
//! cell is finished, the rows as placed ([`Row`]) or none, whether anything
//! is drawn and how many lowerings drew in it; and the statements, those
//! stated before and those of the call, as their caller holds them
//! ([`Given`]). A procedural layout's host gives its own records
//! ([`Typed`]); `_core` gives Python's objects, each of one of
//! statements.py's classes itself, which are final, its strs `str` itself,
//! which it refuses else, and answers for each its kind, its values as
//! written, which a statement's own check ([`crate::checked`]) and the
//! rows' figures read, its text as an f-string writes it, and the
//! comparisons by `is`, `==` and `in` that the Python made of the
//! statements and their fields, a tuple apart from a list, two sets of one
//! value alike. The check's semantics are this crate's, on such plain
//! values: it is the one implementation.
//!
//! What the check reads of the statements' values after a statement's own
//! check passes, it reads of its typed record, as the checks against others
//! that were Rust's already (`block_width_problem`, `spaced_from_shield`)
//! did: the statement's own, and each other statement's that a check reads
//! of its values, typed where the check first reads them; one whose own
//! check refuses it, or that no record holds, the checks of others don't
//! read (proposals/done/lowering_in_rust.md, Exactness). So where a later
//! statement of a call fails its own check, the call is refused in that
//! statement's own words when its turn comes, where the Python read its
//! values in an earlier statement's check. Two checks read no values of
//! another statement but its kind, and so read one that its own check
//! would refuse, as the Python did: a second cuts' mode (`cuts_problem`),
//! by its text, and another statement of matched devices' least
//! enclosures beside one of every matched device
//! (`no_matched_enclosures_problem`).
//!
//! The circuit's symmetry, which the images' checks read, is
//! `circuit::symmetry::partial`'s, a symmetry that is no symmetry taken as
//! none, as the Python took its `SymmetryError`.

use std::collections::{BTreeMap, BTreeSet};

use circuit::devices::{self, Kind as DeviceKind};
use circuit::intents::{matched_members, placed_groups};
use circuit::modules::Modules;
use circuit::symmetry;
use circuit::{Missing, Unsupported};
use circuit_rust_proto::ledare::{Module, Package, intent, port};
use tech::Tech;

use crate::{
    AllowUnrelatedConductors, Cleared, Failure, NoMatchedEnclosures, NoMetals, PlacedGroup,
    Refusal, Relaxation, Relaxed, SameMetal, Sided, SingleCuts, Stated, Value, Widened, Written,
    block_width_problem_by, checked, checked_layers_problem, matched_statement_problem, metals,
    netlist, nets_problem, spaced_from_shield_by, written,
};

/// A kind of statement: statements.py's class of it, the six relaxations
/// each by its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Shielded,
    Cleared,
    Alike,
    Spaced,
    Widened,
    SameMetal,
    SingleCuts,
    Relaxation(Relaxed),
    NoMatchedEnclosures,
    AllowUnrelatedConductors,
    Ordered,
    TwoCuts,
    CutChoices,
    Sided,
}

impl Kind {
    /// The kind of `statement`.
    pub fn of(statement: &Stated) -> Kind {
        match statement {
            Stated::Shielded(_) => Kind::Shielded,
            Stated::Cleared(_) => Kind::Cleared,
            Stated::Alike(_) => Kind::Alike,
            Stated::Spaced(_) => Kind::Spaced,
            Stated::Widened(_) => Kind::Widened,
            Stated::SameMetal(_) => Kind::SameMetal,
            Stated::SingleCuts(_) => Kind::SingleCuts,
            Stated::Relaxation(r) => Kind::Relaxation(r.kind),
            Stated::NoMatchedEnclosures(_) => Kind::NoMatchedEnclosures,
            Stated::AllowUnrelatedConductors(_) => Kind::AllowUnrelatedConductors,
            Stated::Ordered(_) => Kind::Ordered,
            Stated::TwoCuts(_) => Kind::TwoCuts,
            Stated::CutChoices(_) => Kind::CutChoices,
            Stated::Sided(_) => Kind::Sided,
        }
    }

    /// The kind of statements.py's class named `name`; None of any other
    /// name.
    pub fn named(name: &str) -> Option<Kind> {
        Some(match name {
            "Shielded" => Kind::Shielded,
            "Cleared" => Kind::Cleared,
            "Alike" => Kind::Alike,
            "Spaced" => Kind::Spaced,
            "Widened" => Kind::Widened,
            "SameMetal" => Kind::SameMetal,
            "SingleCuts" => Kind::SingleCuts,
            "LeastWidths" => Kind::Relaxation(Relaxed::LeastWidths),
            "NoEndPads" => Kind::Relaxation(Relaxed::NoEndPads),
            "NoNotchFill" => Kind::Relaxation(Relaxed::NoNotchFill),
            "LeastEndCaps" => Kind::Relaxation(Relaxed::LeastEndCaps),
            "LeastEnclosures" => Kind::Relaxation(Relaxed::LeastEnclosures),
            "LeastSpaces" => Kind::Relaxation(Relaxed::LeastSpaces),
            "NoMatchedEnclosures" => Kind::NoMatchedEnclosures,
            "AllowUnrelatedConductors" => Kind::AllowUnrelatedConductors,
            "Ordered" => Kind::Ordered,
            "TwoCuts" => Kind::TwoCuts,
            "CutChoices" => Kind::CutChoices,
            "Sided" => Kind::Sided,
            _ => return None,
        })
    }
}

/// The kind of a native row as the statements' checks read it: a row of
/// transistors, of resistors, of a capacitor or of a diode, or any other, a
/// row of taps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowKind {
    Transistors,
    Taps,
    Resistors,
    Capacitors,
    Diodes,
}

impl RowKind {
    /// The kind that `word` names, as stated_metal.rs's `row_kind` writes
    /// it; None of another word.
    pub fn named(word: &str) -> Option<RowKind> {
        Some(match word {
            "transistors" => RowKind::Transistors,
            "taps" => RowKind::Taps,
            "resistors" => RowKind::Resistors,
            "capacitors" => RowKind::Capacitors,
            "diodes" => RowKind::Diodes,
            _ => return None,
        })
    }
}

/// A native row as placed, as the statements' checks read it: its
/// declaration's name, its frame's name, "" where one frame is placed, and
/// its kind.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Row {
    pub name: String,
    pub frame: String,
    pub kind: RowKind,
}

/// What [`state_problem`] reads of a layout (`_state_problem`'s arguments
/// but the statements): its schematic's package and top module, the
/// rules, whether the cell is finished, its native rows as placed, top to
/// bottom and frame by frame, None before they are, whether nothing is
/// drawn in it, how many routing lowerings drew in it, and whether it is a
/// subcell's drawing, a cut of the block's circuit (`Layout.part`), whose
/// statement of the same metal may name part of a matched group
/// (`statements::block_same_metal_problem`).
#[derive(Clone, Copy)]
pub struct Layout<'a> {
    pub package: &'a Package,
    pub module: &'a Module,
    pub tech: &'a Tech,
    pub frozen: bool,
    pub rows: Option<&'a [Row]>,
    pub bare: bool,
    pub lowerings: usize,
    pub cut: bool,
}

/// The statements that [`state_problem`] reads, as its caller holds them,
/// each by its place among them: those stated before first, then those of
/// the call, as the Python's `stated` is `[*before, *statements]`. Where
/// they are Python's, each answer is Python's own of their values, plain
/// values of statements.py's own classes, and what Python raises the
/// answer's failure.
pub trait Given {
    /// How many there are.
    fn count(&self) -> usize;
    /// The kind of statement `i`: its class, one of statements.py's, which
    /// are final; None where it is of none.
    fn kind(&self, i: usize) -> Option<Kind>;
    /// Statement `i`'s values as written, of its kind, one of no kind's
    /// read as a `Cleared`, by its `rows` (`_core.stated_problem`'s
    /// reading); what reading them raises.
    fn written(&self, i: usize) -> Result<Written, Failure>;
    /// Statement `i` as an f-string writes it, `format(statement, "")`.
    fn text(&self, i: usize) -> Result<String, Failure>;
    /// Whether statements `i` and `j` are one object: Python's `is`.
    fn identical(&self, i: usize, j: usize) -> bool;
    /// Python's `stated[i] == stated[j]`.
    fn equal(&self, i: usize, j: usize) -> Result<bool, Failure>;
    /// Python's `stated[i].layers == stated[j].layers`, of two widths or of
    /// two relaxations.
    fn same_layers(&self, i: usize, j: usize) -> Result<bool, Failure>;
    /// Python's `stated[shield].net in stated[spacing].a`: `by`, the
    /// shield's `by` in its stead, and `b`, the spacing's `b`.
    fn holds(&self, spacing: usize, b: bool, shield: usize, by: bool) -> Result<bool, Failure>;
}

/// Statements as typed records, each its own object, which compare as the
/// records compare: a procedural layout's host's, and the tests'.
#[derive(Clone, Copy, Debug)]
pub struct Typed<'a>(pub &'a [Stated]);

impl Given for Typed<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn kind(&self, i: usize) -> Option<Kind> {
        self.0.get(i).map(Kind::of)
    }

    fn written(&self, i: usize) -> Result<Written, Failure> {
        Ok(written(self.at(i)?))
    }

    fn text(&self, i: usize) -> Result<String, Failure> {
        written(self.at(i)?).text()
    }

    fn identical(&self, i: usize, j: usize) -> bool {
        i == j
    }

    fn equal(&self, i: usize, j: usize) -> Result<bool, Failure> {
        Ok(self.at(i)? == self.at(j)?)
    }

    fn same_layers(&self, i: usize, j: usize) -> Result<bool, Failure> {
        let layers = |statement: &Stated| match statement {
            Stated::Widened(w) => Some(w.layers.clone()),
            Stated::Relaxation(r) => Some(r.layers.clone()),
            _ => None,
        };
        Ok(layers(self.at(i)?) == layers(self.at(j)?))
    }

    fn holds(&self, spacing: usize, b: bool, shield: usize, by: bool) -> Result<bool, Failure> {
        Ok(match (self.at(spacing)?, self.at(shield)?) {
            (Stated::Spaced(s), Stated::Shielded(h)) => {
                let net = if by { &h.by } else { &h.net };
                (if b { &s.b } else { &s.a }).contains(net)
            }
            _ => false,
        })
    }
}

impl Typed<'_> {
    /// Statement `i`, which the check asks of its places alone.
    fn at(&self, i: usize) -> Result<&Stated, Failure> {
        self.0
            .get(i)
            .ok_or_else(|| Failure::Value(format!("no statement at {i}")))
    }
}

/// What [`state_problem`] raises where the Python raised: a statement's
/// value's failure ([`Failure`]); the rules' (`tech::Error`), as the
/// matched cuts' figure reads them; Python's `IndexError`, in its words, of
/// a PDK of no metals where a width names a layer ([`NoMetals`]); or the
/// circuit's symmetry's lookup of a part or a module that the package lacks
/// (`KeyError`) and of a circuit that no caller gives (`ValueError`). A
/// symmetry that is no symmetry the check takes as none.
#[derive(Debug)]
pub enum Raised {
    Value(Failure),
    Rules(tech::Error),
    Index(&'static str),
    Missing(Missing),
    Unsupported(Unsupported),
}

impl From<Failure> for Raised {
    fn from(failure: Failure) -> Raised {
        Raised::Value(failure)
    }
}

/// The Python exception that a [`Raised`] is, as the extension raises it
/// and the drawing program words it ([`Raised::raising`]): a TypeError, a
/// ValueError, a KeyError of its key, an IndexError, the rules' own, which
/// `Tech` raises as it raises them, or what an object's operation raised,
/// raised again.
pub enum Raising {
    Type(String),
    Value(String),
    Key(String),
    Index(String),
    Rules(tech::Error),
    Again(Box<dyn std::any::Any>),
}

/// What the drawing step says where a [`Raising`] ended it
/// ([`Raising::said`]): a ValueError's words, the rules' TechError's among
/// them, which `stick_layout` says after its banner; or another class's
/// name and its words, as its `str()` gives them, a KeyError's its key's
/// repr, which ended it in a traceback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Refused(String),
    Traceback(&'static str, String),
}

impl Raising {
    /// Its Python class's name and its words, as its `str()` gives them, a
    /// KeyError's its key's repr: what a traceback's last line says. The
    /// rules' failures as `Tech` raises them (`tech::Class`); an object's
    /// operation, which no statement of a message's or a script's has, as
    /// the extension raises one that isn't Python's.
    pub fn python(self) -> (&'static str, String) {
        match self {
            Raising::Type(words) => ("TypeError", words),
            Raising::Value(words) => ("ValueError", words),
            Raising::Key(key) => ("KeyError", ledare_literals::quoted(&key)),
            Raising::Index(words) => ("IndexError", words),
            Raising::Rules(error) => (error.class().name(), error.to_string()),
            Raising::Again(_) => ("RuntimeError", "an exception of no Python's".to_string()),
        }
    }

    /// What the drawing step says of it: a ValueError's words, the rules'
    /// TechError's among them, after its banner; another in a traceback.
    pub fn said(self) -> Said {
        let refused = match &self {
            Raising::Value(_) => true,
            Raising::Rules(error) => error.class() == tech::Class::TechError,
            _ => false,
        };
        match self.python() {
            (_, words) if refused => Said::Refused(words),
            (class, words) => Said::Traceback(class, words),
        }
    }
}

impl Raised {
    /// The Python exception that this is: a statement's value's failure
    /// its own; the circuit's lookup of a part or a module that the
    /// package lacks a KeyError, and of a circuit that no caller gives a
    /// ValueError.
    pub fn raising(self) -> Raising {
        match self {
            Raised::Value(Failure::Type(words)) => Raising::Type(words),
            Raised::Value(Failure::Value(words)) => Raising::Value(words),
            Raised::Value(Failure::Raised(error)) => Raising::Again(error),
            Raised::Rules(error) => Raising::Rules(error),
            Raised::Index(words) => Raising::Index(words.to_string()),
            Raised::Missing(missing) => Raising::Key(missing.0),
            Raised::Unsupported(unsupported) => Raising::Value(unsupported.0),
        }
    }
}

/// That a statement of rows kept clear names none, where `cleared_rows`
/// read its first: Python's `IndexError`, in its words (`WORDS`), which
/// no statement that its own check passes reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRows;

impl NoRows {
    pub const WORDS: &str = "list index out of range";
}

/// Each statement's own check, as the check first asks it: its outcome,
/// its record where it passes, kept so that each statement is checked
/// once, where it first is (`typing`, `stated_problem`).
struct Checks {
    found: Vec<Option<Result<Option<Stated>, Refusal>>>,
}

impl Checks {
    fn new(count: usize) -> Checks {
        Checks {
            found: vec![None; count],
        }
    }

    /// Statement `i`'s own check (`stated_problem`): its record, None
    /// where no record holds it, or its refusal; what it raises.
    fn own(
        &mut self,
        given: &impl Given,
        i: usize,
    ) -> Result<Result<Option<Stated>, Refusal>, Failure> {
        if let Some(Some(found)) = self.found.get(i) {
            return Ok(found.clone());
        }
        let found = checked(&given.written(i)?)?;
        if let Some(place) = self.found.get_mut(i) {
            *place = Some(found.clone());
        }
        Ok(found)
    }

    /// Statement `i`'s record, where its own check passes and a record
    /// holds it; what its check raises.
    fn record(&mut self, given: &impl Given, i: usize) -> Result<Option<Stated>, Failure> {
        Ok(self.own(given, i)?.unwrap_or(None))
    }

    /// The records of the statements of `kinds`, of those that type, each
    /// with its place, in their order (`_core`'s `typing`).
    fn of_kinds(
        &mut self,
        given: &impl Given,
        kinds: &[Kind],
    ) -> Result<(Vec<Stated>, Vec<usize>), Failure> {
        let (mut found, mut places) = (Vec::new(), Vec::new());
        for k in 0..given.count() {
            if !given.kind(k).is_some_and(|kind| kinds.contains(&kind)) {
                continue;
            }
            if let Some(record) = self.record(given, k)? {
                found.push(record);
                places.push(k);
            }
        }
        Ok((found, places))
    }
}

/// The circuit's mirror images of nets (`symmetry.partial`), found once
/// where the images' checks first ask: None where the circuit's symmetry
/// is no symmetry, as the Python's `except symmetry.SymmetryError` took it.
#[derive(Default)]
struct Images {
    found: Option<Option<symmetry::Map>>,
}

impl Images {
    fn of(&mut self, layout: &Layout<'_>) -> Result<Option<&symmetry::Map>, Raised> {
        if self.found.is_none() {
            let modules = Modules::of(layout.package);
            self.found = Some(match symmetry::partial(&modules, &layout.module.name) {
                Ok(images) => Some(images),
                Err(symmetry::Failure::Symmetry(_)) => None,
                Err(symmetry::Failure::Missing(missing)) => return Err(Raised::Missing(missing)),
                Err(symmetry::Failure::Unsupported(unsupported)) => {
                    return Err(Raised::Unsupported(unsupported));
                }
            });
        }
        Ok(self.found.as_ref().and_then(Option::as_ref))
    }
}

/// `items` joined by `sep`.
fn joined<S: AsRef<str>>(items: impl IntoIterator<Item = S>, sep: &str) -> String {
    items
        .into_iter()
        .map(|item| item.as_ref().to_string())
        .collect::<Vec<_>>()
        .join(sep)
}

/// `sorted(set(items) - set(of))`.
fn without<'a>(items: &'a [String], of: &BTreeSet<&str>) -> Vec<&'a str> {
    let set: BTreeSet<&str> = items.iter().map(String::as_str).collect();
    set.into_iter().filter(|n| !of.contains(n)).collect()
}

/// `sorted(set(a) & set(b))`.
fn both<'a>(a: &'a [String], b: &[String]) -> Vec<&'a str> {
    let set: BTreeSet<&str> = a.iter().map(String::as_str).collect();
    set.into_iter()
        .filter(|n| b.iter().any(|m| m == n))
        .collect()
}

/// The words of statement `i`'s own check's refusal, after its text where
/// the Python wrote `f"{statement}: {words}"` (`_core.stated_problem`).
fn refused(given: &impl Given, i: usize, refusal: Refusal) -> Result<String, Failure> {
    Ok(if refusal.of_text {
        format!("{}: {}", given.text(i)?, refusal.words)
    } else {
        refusal.words
    })
}

/// Why the statements of `given` from place `before` on can't be stated of
/// `layout` (`Layout.state`, `Snapshot.state`), those before them stated
/// already, in the words that `state` raises, after the block's name; None
/// if they can (`_state_problem`).
pub fn state_problem(
    layout: &Layout<'_>,
    given: &impl Given,
    before: usize,
) -> Result<Option<String>, Raised> {
    problem(layout, given, before, true)
}

/// [`state_problem`] but for the checks against all the statements, of the
/// images of a net's single cuts and relaxations under the schematic's
/// symmetry, which a procedural layout's host makes after its run
/// ([`images_problem`]), as a script may state a net's image after the net
/// (proposals/done/procedural_layouts.md, "Statements").
pub fn state_problem_but_images(
    layout: &Layout<'_>,
    given: &impl Given,
    before: usize,
) -> Result<Option<String>, Raised> {
    problem(layout, given, before, false)
}

/// Why the statements of `given` can't all be stated of `layout` by the
/// checks against all of them that [`state_problem`] makes after each
/// statement's own (`_single_images_problem`, `_relaxation_images_problem`):
/// the place of the statement that they refuse, and the words that `state`
/// raises, after the block's name; None if they can.
pub fn images_problem(
    layout: &Layout<'_>,
    given: &impl Given,
) -> Result<Option<(usize, String)>, Raised> {
    let name = layout.package.top.as_str();
    let mut checks = Checks::new(given.count());
    let mut images = Images::default();
    let mut found = single_images_problem(layout, given, &mut checks, &mut images)?;
    if found.is_none() {
        found = relaxation_images_problem(layout, given, &mut checks, &mut images)?;
    }
    Ok(found.map(|(k, wrong)| (k, format!("{name}: {wrong}"))))
}

/// [`state_problem`], or with `images` false
/// [`state_problem_but_images`].
fn problem(
    layout: &Layout<'_>,
    given: &impl Given,
    before: usize,
    images: bool,
) -> Result<Option<String>, Raised> {
    let name = layout.package.top.as_str();
    if layout.frozen {
        return Ok(Some(format!("{name} is finished and can't change")));
    }
    let count = given.count();
    let statements = before.min(count)..count;
    let without_rows = |kind: Option<Kind>| {
        matches!(
            kind,
            Some(
                Kind::SingleCuts
                    | Kind::TwoCuts
                    | Kind::CutChoices
                    | Kind::NoMatchedEnclosures
                    | Kind::AllowUnrelatedConductors
                    | Kind::Ordered
                    | Kind::Sided
                    | Kind::Relaxation(_)
            )
        )
    };
    if layout.rows.is_none() && !statements.clone().all(|i| without_rows(given.kind(i))) {
        return Ok(Some(format!("{name}: state techniques after place_rows")));
    }
    let declined = (statements.clone()).find(|&i| given.kind(i) == Some(Kind::NoMatchedEnclosures));
    if let Some(declined) = declined
        && (layout.rows.is_some() || !layout.bare)
    {
        return Ok(Some(format!(
            "{name}: {}: state the matched devices' least enclosures before anything is drawn, as \
             the rows and the resistors draw by them",
            given.text(declined)?
        )));
    }
    // The rows' poly and diffusion figures at the PDK's least, the block's
    // own: poly to COMP (`layers="poly"`, GF180MCU's DFM.7 and DFM.8) and a
    // step's wider gate (`layers="diff"`, DFM.11). Read as written, before
    // the statements' own checks, by Python's sets.
    let figures = Value::tuple(&["poly".to_string(), "diff".to_string()]);
    let mut rows_least = Vec::new();
    for i in statements.clone() {
        if given.kind(i) != Some(Kind::Relaxation(Relaxed::LeastSpaces)) {
            continue;
        }
        let Written::Relaxation { nets, layers, .. } = given.written(i)? else {
            continue;
        };
        if !Value::common(&figures, &layers)?.is_empty() {
            rows_least.push((i, nets, layers));
        }
    }
    for (i, nets, layers) in &rows_least {
        // `set(layers) - {"poly", "diff"}`, of what set(layers) holds
        // beside its figures.
        if nets.truthy()? || layers.distinct()? > Value::common(layers, &figures)?.len() {
            return Ok(Some(format!(
                "{name}: {}: the rows' poly and diffusion figures are the block's, of no net, and \
                 of no metal",
                given.text(*i)?
            )));
        }
        if layout.rows.is_some() || !layout.bare {
            return Ok(Some(format!(
                "{name}: {}: state the rows' least figures before anything is drawn, as the rows \
                 draw by them",
                given.text(*i)?
            )));
        }
    }
    let power: BTreeSet<&str> = layout
        .module
        .ports
        .iter()
        .filter(|p| {
            let role = p.role.to_i32();
            role == port::Role::SUPPLY as i32 || role == port::Role::GROUND as i32
        })
        .map(|p| p.name.as_str())
        .collect();
    let mut checks = Checks::new(count);
    let mut shields: BTreeMap<String, String> = BTreeMap::new();
    for k in 0..statements.start {
        if given.kind(k) != Some(Kind::Shielded) {
            continue;
        }
        if let Some(Stated::Shielded(shield)) = checks.record(given, k)? {
            shields.insert(shield.net, shield.by);
        }
    }
    for i in statements.clone() {
        let kind = given.kind(i);
        let (mut wrong, record) = match checks.own(given, i)? {
            Ok(record) => (String::new(), record),
            Err(refusal) => (refused(given, i, refusal)?, None),
        };
        if wrong.is_empty() {
            match (kind, &record, layout.rows) {
                (Some(Kind::Shielded), Some(Stated::Shielded(shield)), _) => {
                    let held_by = (shields.entry(shield.net.clone()))
                        .or_insert_with(|| shield.by.clone())
                        .clone();
                    // The shielded net and its shield are the schematic's,
                    // as Stick's front end holds a diagram's `shield`;
                    // whether one has a column the drawing finds.
                    let named = [shield.net.as_str(), shield.by.as_str()];
                    if let Some(unknown) = nets_problem(layout.module, name, named) {
                        wrong = format!("{}: {unknown}", given.text(i)?);
                    } else if !power.contains(shield.by.as_str()) {
                        wrong = format!(
                            "{}: {} is not a supply or ground port, which a shield is",
                            given.text(i)?,
                            shield.by
                        );
                    } else if held_by != shield.by {
                        wrong = format!(
                            "{}: {} is already shielded by {held_by}",
                            given.text(i)?,
                            shield.net
                        );
                    }
                }
                // Rows kept clear and gaps held alike are refused before
                // the rows are placed.
                (Some(Kind::Cleared), Some(Stated::Cleared(cleared)), Some(rows)) => {
                    // Where frames stand side by side, the rows of the frame
                    // of the first that it names that is placed, which are
                    // next to each other; where it names none that is, every
                    // row.
                    let owner = (cleared.rows.iter())
                        .find_map(|n| rows.iter().find(|r| &r.name == n).map(|r| &r.frame));
                    let held: Vec<Row> = (rows.iter())
                        .filter(|r| owner.is_none_or(|owner| &r.frame == owner))
                        .cloned()
                        .collect();
                    match cleared_rows(cleared, &held) {
                        Ok(Ok(_)) => {}
                        Ok(Err(words)) => wrong = format!("{}: {words}", given.text(i)?),
                        Err(NoRows) => return Err(Raised::Index(NoRows::WORDS)),
                    }
                }
                (Some(Kind::Alike), _, Some(rows)) => wrong = alike_problem(given, i, rows)?,
                _ => {}
            }
        }
        if wrong.is_empty()
            && kind == Some(Kind::Widened)
            && let Some(Stated::Widened(statement)) = &record
        {
            wrong = width_problem(layout, given, &mut checks, i, statement)?;
        }
        if wrong.is_empty()
            && kind == Some(Kind::Spaced)
            && let Some(Stated::Spaced(statement)) = &record
        {
            let mut sides: BTreeSet<&str> = statement.a.iter().map(String::as_str).collect();
            sides.extend(statement.b.iter().map(String::as_str));
            if let Some(unknown) = nets_problem(layout.module, name, sides) {
                wrong = format!("{}: {unknown}", given.text(i)?);
            }
        }
        if wrong.is_empty() && matches!(kind, Some(Kind::Shielded | Kind::Spaced)) {
            wrong = shield_problem(given, &mut checks, i)?;
        }
        if wrong.is_empty()
            && kind == Some(Kind::SameMetal)
            && let Some(Stated::SameMetal(statement)) = &record
        {
            wrong = same_metal_problem(layout, statement);
        }
        if wrong.is_empty()
            && kind == Some(Kind::SingleCuts)
            && let Some(Stated::SingleCuts(statement)) = &record
        {
            wrong = single_cuts_problem(given, &mut checks, i, statement, layout.module, name)?;
        }
        if wrong.is_empty()
            && matches!(kind, Some(Kind::TwoCuts | Kind::CutChoices))
            && let Some(statement) = &record
        {
            wrong = cuts_problem(given, &mut checks, i, statement)?;
        }
        if wrong.is_empty()
            && kind == Some(Kind::Sided)
            && let Some(Stated::Sided(statement)) = &record
        {
            wrong = side_problem(given, &mut checks, i, statement)?;
        }
        if wrong.is_empty()
            && kind == Some(Kind::NoMatchedEnclosures)
            && let Some(Stated::NoMatchedEnclosures(statement)) = &record
        {
            wrong = no_matched_enclosures_problem(layout, given, &mut checks, i, statement)?;
        }
        if wrong.is_empty()
            && kind == Some(Kind::AllowUnrelatedConductors)
            && let Some(Stated::AllowUnrelatedConductors(statement)) = &record
        {
            wrong = allowed_unrelated_problem(layout, statement);
        }
        if wrong.is_empty()
            && matches!(kind, Some(Kind::Relaxation(_)))
            && let Some(Stated::Relaxation(statement)) = &record
        {
            let named: BTreeSet<&str> = statement.nets.iter().map(String::as_str).collect();
            let unknown = nets_problem(layout.module, name, named);
            let mut layers: BTreeSet<&str> = if statement.kind == Relaxed::LeastEndCaps {
                BTreeSet::from(["poly"])
            } else {
                metals(layout.tech).iter().map(String::as_str).collect()
            };
            if matches!(statement.kind, Relaxed::NoEndPads | Relaxed::NoNotchFill)
                && layout.tech.has("poly")
            {
                layers.insert("poly");
            }
            if statement.kind == Relaxed::LeastSpaces {
                // The rows' poly-to-diffusion and step figures.
                layers.extend(["poly", "diff"]);
            }
            let invalid = without(&statement.layers, &layers);
            if let Some(unknown) = unknown {
                wrong = format!("{}: {unknown}", given.text(i)?);
            } else if !invalid.is_empty() {
                wrong = format!(
                    "{}: unknown layers {}",
                    given.text(i)?,
                    joined(&invalid, ", ")
                );
            } else {
                wrong = relaxation_problem(given, &mut checks, i, statement)?;
            }
        }
        if !wrong.is_empty() {
            return Ok(Some(format!("{name}: {wrong}")));
        }
    }
    if images {
        let mut images = Images::default();
        let mut found = single_images_problem(layout, given, &mut checks, &mut images)?;
        if found.is_none() {
            found = relaxation_images_problem(layout, given, &mut checks, &mut images)?;
        }
        if let Some((_, wrong)) = found {
            return Ok(Some(format!("{name}: {wrong}")));
        }
    }
    // A lowering that drew has made room at the vias that it found, and
    // taken their pads' sides; a cell that lowers several graphs states its
    // vias before the first.
    let mut late = None;
    for i in statements {
        let found = match given.kind(i) {
            Some(Kind::SingleCuts) => {
                matches!(checks.record(given, i)?, Some(Stated::SingleCuts(cuts)) if !cuts.at.is_empty())
            }
            Some(Kind::TwoCuts | Kind::CutChoices | Kind::Sided) => true,
            _ => false,
        };
        if found {
            late = Some(i);
            break;
        }
    }
    if let Some(late) = late
        && layout.lowerings != 0
    {
        let what = match given.kind(late) {
            Some(Kind::SingleCuts) => "single cuts at vias",
            Some(Kind::Sided) => "the vias' pads' sides",
            _ => "the vias' cuts",
        };
        return Ok(Some(format!(
            "{name}: {}: state {what} before lowering the routing that draws them",
            given.text(late)?
        )));
    }
    Ok(None)
}

/// The statements of `layout` once `call` is stated on it, `before` those
/// stated already (`Layout.state`): `before` as they are where `call` is
/// empty; else refused in the words of its check ([`state_problem`]), or
/// `before` and then each of `call` that isn't stated already, as
/// `Layout.state` adds them; and what the check raises.
pub fn stating(
    layout: &Layout<'_>,
    before: Vec<Stated>,
    call: Vec<Stated>,
) -> Result<Result<Vec<Stated>, String>, Raised> {
    stated(layout, before, call, true)
}

/// [`stating`] by [`state_problem_but_images`]: the images' checks are
/// left to the caller's [`images_problem`], after it states the last.
pub fn stating_but_images(
    layout: &Layout<'_>,
    before: Vec<Stated>,
    call: Vec<Stated>,
) -> Result<Result<Vec<Stated>, String>, Raised> {
    stated(layout, before, call, false)
}

/// [`stating`], or with `images` false [`stating_but_images`].
fn stated(
    layout: &Layout<'_>,
    before: Vec<Stated>,
    call: Vec<Stated>,
    images: bool,
) -> Result<Result<Vec<Stated>, String>, Raised> {
    if call.is_empty() {
        return Ok(Ok(before));
    }
    let count = before.len();
    let all: Vec<Stated> = before.iter().chain(&call).cloned().collect();
    if let Some(words) = problem(layout, &Typed(&all), count, images)? {
        return Ok(Err(words));
    }
    let mut stated = before;
    for statement in call {
        if !stated.contains(&statement) {
            stated.push(statement);
        }
    }
    Ok(Ok(stated))
}

/// Why width `statement`, statement `i`, isn't stated with the others, in
/// `layout`'s block: `_core`'s `block_width_problem` of it, of the widths
/// that type, each one's layers compared with its own by Python's `==`; ""
/// if it can be stated.
fn width_problem(
    layout: &Layout<'_>,
    given: &impl Given,
    checks: &mut Checks,
    i: usize,
    statement: &Widened,
) -> Result<String, Raised> {
    let (found, places) = checks.of_kinds(given, &[Kind::Widened])?;
    // A PDK of no metals raises where the Python read its first.
    checked_layers_problem(layout.tech, statement)
        .map_err(|NoMetals| Raised::Index(NoMetals::WORDS))?;
    let same = |k: usize| match places.get(k) {
        Some(&place) => given.same_layers(place, i),
        None => Ok(false),
    };
    let name = layout.package.top.as_str();
    Ok(
        block_width_problem_by(layout.tech, statement, &found, layout.module, name, same)?
            .unwrap_or_default(),
    )
}

/// Why statement `i`, a shield or a spacing, isn't stated with the others:
/// `_core`'s `spaced_from_shield` of it, of the shields and spacings that
/// type, compared with it by Python's `is` and `==`, a net found in a
/// spacing's side by Python's `in`; "" if it can be stated.
fn shield_problem(given: &impl Given, checks: &mut Checks, i: usize) -> Result<String, Failure> {
    let (found, places) = checks.of_kinds(given, &[Kind::Shielded, Kind::Spaced])?;
    let place = |k: usize| places.get(k).copied();
    let is = |k: usize| match place(k) {
        Some(k) => Ok(given.identical(k, i) || given.equal(k, i)?),
        None => Ok(false),
    };
    let holds = |k: usize, b: bool, h: usize, by: bool| match (place(k), place(h)) {
        (Some(k), Some(h)) => given.holds(k, b, h, by),
        _ => Ok(false),
    };
    Ok(spaced_from_shield_by(&found, is, holds)?.unwrap_or_default())
}

/// Why `statement` isn't stated of `layout`'s block: [`matched_problem`]
/// of it; "" if it can be stated.
fn same_metal_problem(layout: &Layout<'_>, statement: &SameMetal) -> String {
    matched_problem(layout, &Stated::SameMetal(statement.clone()))
}

/// Why `statement`, of the same metal or a waiver of a matched group's
/// keep-off, can't be stated of `layout`'s block: the crate's one check of a
/// statement's members (`matched_statement_problem`), which the routing
/// lowering makes too, so that the two never disagree. A statement names
/// the block's own devices by their names, or a placed block's by their
/// paths ("XC/M1", "X1/X3/M1"), here held to the groups of every block that
/// the schematic places, at any depth (`circuit::intents::placed_groups`),
/// as the rows of cells record those that they place and a Python layout
/// places others by `Cell.place`; "" if it can be stated.
fn matched_problem(layout: &Layout<'_>, statement: &Stated) -> String {
    let groups: Vec<PlacedGroup> = placed_groups(layout.package, layout.module)
        .into_iter()
        .map(|g| PlacedGroup {
            group: g.group,
            members: g.members,
            mosfets: g.mosfets,
            no_unrelated_conductors: g.no_unrelated_conductors,
            equal_metal_coverage: g.equal_metal_coverage,
        })
        .collect();
    let name = layout.package.top.as_str();
    matched_statement_problem(
        layout.module,
        name,
        layout.frozen,
        statement,
        &groups,
        layout.cut,
    )
    .unwrap_or_default()
}

/// Why single cuts `statement`, statement `i`, aren't stated with the
/// others, in block `name`, whose schematic's module is `module`: a net that
/// the module hasn't ([`nets_problem`]); one that another statement names,
/// where either states it whole, without `at`, as statements that name vias
/// may share nets, each with its reason; or a via that another statement
/// names too; "" if it can be stated (`_single_cuts_problem`).
fn single_cuts_problem(
    given: &impl Given,
    checks: &mut Checks,
    i: usize,
    statement: &SingleCuts,
    module: &Module,
    name: &str,
) -> Result<String, Failure> {
    let named: BTreeSet<&str> = statement.nets.iter().map(String::as_str).collect();
    if let Some(unknown) = nets_problem(module, name, named) {
        return Ok(format!("{}: {unknown}", given.text(i)?));
    }
    for k in 0..given.count() {
        if given.identical(k, i) || given.kind(k) != Some(Kind::SingleCuts) || given.equal(k, i)? {
            continue;
        }
        let Some(Stated::SingleCuts(other)) = checks.record(given, k)? else {
            continue;
        };
        let shared = both(&other.nets, &statement.nets);
        let (other_at, own_at) = (!other.at.is_empty(), !statement.at.is_empty());
        if !shared.is_empty() && !(other_at || own_at) {
            return Ok(format!(
                "{}: {} already keep single cuts, by {}",
                given.text(i)?,
                joined(&shared, " and "),
                given.text(k)?
            ));
        }
        if !shared.is_empty() && !(other_at && own_at) {
            let (whole, named) = if own_at { (k, i) } else { (i, k) };
            return Ok(format!(
                "{}: {} would keep single cuts at every connection, by {}, and at the vias that \
                 {} names: state a net whole or by its vias, not both",
                given.text(i)?,
                joined(&shared, " and "),
                given.text(whole)?,
                given.text(named)?
            ));
        }
        let twice = both(&other.at, &statement.at);
        if !twice.is_empty() {
            return Ok(format!(
                "{}: {} names {} too",
                given.text(i)?,
                given.text(k)?,
                joined(&twice, " and ")
            ));
        }
    }
    Ok(String::new())
}

/// Why relaxation `statement`, statement `i`, isn't stated with the others:
/// a statement of its kind that covers some of the same lines too, by a
/// net and a layer of both (an empty scope covers every one), each line
/// being kept at the least by one statement, with its reason; "" if it can
/// be stated (`_relaxation_problem`).
fn relaxation_problem(
    given: &impl Given,
    checks: &mut Checks,
    i: usize,
    statement: &Relaxation,
) -> Result<String, Failure> {
    // `sorted(set(a) & set(b))` where both are given, else the one given,
    // sorted, or nothing.
    let scope = |own: &[String], other: &[String]| -> Vec<String> {
        if !own.is_empty() && !other.is_empty() {
            return both(own, other).into_iter().map(str::to_string).collect();
        }
        let mut found = if own.is_empty() { other } else { own }.to_vec();
        found.sort();
        found
    };
    for k in 0..given.count() {
        if given.identical(k, i) || given.kind(k) != given.kind(i) {
            continue;
        }
        if given.equal(k, i)? {
            continue;
        }
        let Some(Stated::Relaxation(other)) = checks.record(given, k)? else {
            continue;
        };
        let nets = scope(&statement.nets, &other.nets);
        let layers = scope(&statement.layers, &other.layers);
        if (!statement.nets.is_empty() && !other.nets.is_empty() && nets.is_empty())
            || (!statement.layers.is_empty() && !other.layers.is_empty() && layers.is_empty())
        {
            continue;
        }
        // Two that name vias cover the same lines only at a via of both.
        if statement.kind == Relaxed::NoEndPads
            && other.kind == Relaxed::NoEndPads
            && !statement.at.is_empty()
            && !other.at.is_empty()
            && both(&statement.at, &other.at).is_empty()
        {
            continue;
        }
        let whose = if nets.is_empty() {
            "every net's".to_string()
        } else {
            format!("{}'s", nets.join(" and "))
        };
        let place = if layers.is_empty() {
            "every layer".to_string()
        } else {
            layers.join(" and ")
        };
        return Ok(format!(
            "{}: {} covers {whose} lines on {place} too",
            given.text(i)?,
            given.text(k)?
        ));
    }
    Ok(String::new())
}

/// Why gaps alike, statement `i`, can't hold gaps between `rows` equal: a
/// gap that isn't two adjacent rows of one frame, the one above the other;
/// "" if each is (`_alike_problem`). Its gaps are read as written, each
/// unpacked to its two rows as Python's `for upper, lower in gaps` does,
/// as a statement that no record holds passes its own check.
fn alike_problem(given: &impl Given, i: usize, rows: &[Row]) -> Result<String, Failure> {
    let frames: Vec<&str> = rows.iter().map(|r| r.frame.as_str()).collect();
    let gaps: BTreeSet<(&str, &str)> = row_gaps::adjacent(&frames)
        .into_iter()
        .filter_map(|(u, v)| Some((rows.get(u)?.name.as_str(), rows.get(v)?.name.as_str())))
        .collect();
    let Written::Alike {
        gaps: given_gaps, ..
    } = given.written(i)?
    else {
        return Ok(String::new());
    };
    for gap in given_gaps.items()? {
        let (upper, lower) = crate::unpacked(&gap?)?;
        let held = match (upper.str(), lower.str()) {
            (Some(u), Some(l)) => gaps.contains(&(u, l)),
            _ => false,
        };
        if !held {
            return Ok(format!(
                "{}: {} and {} aren't two adjacent rows of one frame, the first above the second",
                given.text(i)?,
                upper.text()?,
                lower.text()?
            ));
        }
    }
    Ok(String::new())
}

/// Why the single cuts stated can't hold: a net stated whole whose image
/// under the schematic's symmetry (`symmetry::partial`) isn't, or is
/// stated by its vias, as mirror images take their cuts alike, with the
/// place of the statement that it refuses; None if none is
/// (`_single_images_problem`). The lowering holds the vias that statements
/// name so.
fn single_images_problem(
    layout: &Layout<'_>,
    given: &impl Given,
    checks: &mut Checks,
    images: &mut Images,
) -> Result<Option<(usize, String)>, Raised> {
    // Each net stated whole, with the last statement that states it, and
    // each net stated by its vias.
    let mut single: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_vias: BTreeSet<String> = BTreeSet::new();
    for k in 0..given.count() {
        if given.kind(k) != Some(Kind::SingleCuts) {
            continue;
        }
        if let Some(Stated::SingleCuts(cuts)) = checks.record(given, k)?
            && cuts.at.is_empty()
        {
            for net in cuts.nets {
                single.insert(net, k);
            }
        }
    }
    if single.is_empty() {
        return Ok(None);
    }
    let Some(images) = images.of(layout)? else {
        return Ok(None);
    };
    for k in 0..given.count() {
        if given.kind(k) != Some(Kind::SingleCuts) {
            continue;
        }
        if let Some(Stated::SingleCuts(cuts)) = checks.record(given, k)?
            && !cuts.at.is_empty()
        {
            by_vias.extend(cuts.nets);
        }
    }
    for (net, &k) in &single {
        let image = images.get(net).unwrap_or(net);
        if image != net && by_vias.contains(image) {
            return Ok(Some((
                k,
                format!(
                    "{}: {net}'s image under the schematic's symmetry, {image}, is stated by its \
                 vias: state both whole or both by their vias, as mirror images take their cuts \
                 alike",
                    given.text(k)?
                ),
            )));
        }
        if image != net && !single.contains_key(image) {
            return Ok(Some((
                k,
                format!(
                    "{}: {net}'s image under the schematic's symmetry, {image}, keeps two cuts: \
                 state it too, as mirror images take their cuts alike",
                    given.text(k)?
                ),
            )));
        }
    }
    Ok(None)
}

/// Why the relaxations stated can't hold: an opt-out of a paired net that
/// doesn't also cover its mirror image, by a statement of its kind on the
/// same layers, with the place of the statement that it refuses; None if
/// none is (`_relaxation_images_problem`).
fn relaxation_images_problem(
    layout: &Layout<'_>,
    given: &impl Given,
    checks: &mut Checks,
    images: &mut Images,
) -> Result<Option<(usize, String)>, Raised> {
    let mut scoped: Vec<(usize, Relaxation)> = Vec::new();
    for k in 0..given.count() {
        if !matches!(given.kind(k), Some(Kind::Relaxation(_))) {
            continue;
        }
        if let Some(Stated::Relaxation(relaxation)) = checks.record(given, k)? {
            scoped.push((k, relaxation));
        }
    }
    if scoped.is_empty() {
        return Ok(None);
    }
    let Some(images) = images.of(layout)? else {
        return Ok(None);
    };
    for (k, statement) in &scoped {
        for net in &statement.nets {
            let image = images.get(net).unwrap_or(net);
            if image == net {
                continue;
            }
            let mut covered = false;
            for (j, other) in &scoped {
                if given.kind(*j) == given.kind(*k)
                    && given.same_layers(*j, *k)?
                    && (other.nets.is_empty() || other.nets.contains(image))
                {
                    covered = true;
                    break;
                }
            }
            if !covered {
                return Ok(Some((
                    *k,
                    format!(
                        "{}: {net}'s mirror image {image} needs the same opt-out on the same \
                         layers",
                        given.text(*k)?
                    ),
                )));
            }
        }
    }
    Ok(None)
}

/// Why `statement`, of allowed unrelated conductors, can't hold: its
/// members aren't all the members of one matched group that asks for no
/// unrelated conductors, of the block's own by their names or of a block
/// that it places by their paths ([`matched_problem`]); "" if they are
/// (`_allowed_unrelated_problem`).
fn allowed_unrelated_problem(layout: &Layout<'_>, statement: &AllowUnrelatedConductors) -> String {
    matched_problem(layout, &Stated::AllowUnrelatedConductors(statement.clone()))
}

/// Whether a device of `kind` is a transistor or a resistor, whose cuts
/// the rows and the resistors enclose as the PDK asks for a matched
/// device's (`_transistor_or_resistor`).
fn transistor_or_resistor(kind: Option<DeviceKind>) -> bool {
    match kind {
        Some(DeviceKind::Mosfet | DeviceKind::PdkResistor) => true,
        Some(
            DeviceKind::PdkCapacitor
            | DeviceKind::PdkDiode
            | DeviceKind::IdealResistor
            | DeviceKind::IdealCapacitor
            | DeviceKind::IdealInductor
            | DeviceKind::VoltageSource
            | DeviceKind::CurrentSource
            | DeviceKind::Vcvs
            | DeviceKind::Vccs
            | DeviceKind::Switch,
        )
        | None => false,
    }
}

/// Why `statement`, statement `i`, of matched devices' least enclosures,
/// can't hold: the PDK holds no figure for a matched device's cuts, or the
/// block has no matched transistor or resistor, so that it declines
/// nothing; a device that is no matched transistor or resistor of the
/// block's; one that another statement names, or a statement of every
/// matched device beside another; or a matched group that it names in
/// part, as a group's members' cuts are drawn alike; "" if it can be
/// stated (`_no_matched_enclosures_problem`).
fn no_matched_enclosures_problem(
    layout: &Layout<'_>,
    given: &impl Given,
    checks: &mut Checks,
    i: usize,
    statement: &NoMatchedEnclosures,
) -> Result<String, Raised> {
    let name = layout.package.top.as_str();
    if !layout.tech.holds_matched_cuts().map_err(Raised::Rules)? {
        return Ok(format!(
            "{}: {} holds no figure for a matched device's cuts, so there is nothing to decline",
            given.text(i)?,
            layout.tech.name()
        ));
    }
    let netlist = netlist(layout.module);
    let devices: BTreeSet<&str> = (netlist.devices.iter())
        .filter(|d| transistor_or_resistor(devices::kind(d)))
        .map(|d| d.name.as_str())
        .collect();
    let members: BTreeSet<&str> = (matched_members(layout.module).into_iter())
        .filter(|m| devices.contains(m))
        .collect();
    if members.is_empty() {
        return Ok(format!(
            "{}: {name} has no matched transistor or resistor, so there is nothing to decline",
            given.text(i)?
        ));
    }
    let unknown = without(&statement.devices, &members);
    if !unknown.is_empty() {
        let is = if unknown.len() == 1 { "is" } else { "are" };
        return Ok(format!(
            "{}: {} {is} no matched transistor or resistor of {name}",
            given.text(i)?,
            joined(&unknown, " and ")
        ));
    }
    let others: Vec<usize> = (0..given.count())
        .filter(|&k| given.kind(k) == Some(Kind::NoMatchedEnclosures) && !given.identical(k, i))
        .collect();
    if !others.is_empty() {
        // `any(not s.devices for s in others)`, read up to the first.
        let mut every = statement.devices.is_empty();
        for &k in &others {
            if every {
                break;
            }
            if let Some(Stated::NoMatchedEnclosures(other)) = checks.record(given, k)? {
                every = other.devices.is_empty();
            }
        }
        if every {
            return Ok(format!(
                "{}: another statement of matched devices' least enclosures stands beside one of \
                 every matched device",
                given.text(i)?
            ));
        }
    }
    let mut theirs: Vec<String> = Vec::new();
    for &k in &others {
        if let Some(Stated::NoMatchedEnclosures(other)) = checks.record(given, k)? {
            theirs.extend(other.devices);
        }
    }
    let twice = both(&statement.devices, &theirs);
    if !twice.is_empty() {
        return Ok(format!(
            "{}: another statement names {} too",
            given.text(i)?,
            joined(&twice, " and ")
        ));
    }
    let named: BTreeSet<&str> = if statement.devices.is_empty() {
        members.clone()
    } else {
        statement.devices.iter().map(String::as_str).collect()
    };
    for intent in &netlist.intents {
        let Some(intent::Kind::Match(group)) = &intent.kind else {
            continue;
        };
        let group: BTreeSet<&str> = (group.members.iter())
            .map(String::as_str)
            .filter(|m| members.contains(m))
            .collect();
        let shared: Vec<&str> = group.intersection(&named).copied().collect();
        if !shared.is_empty() && !group.is_subset(&named) {
            return Ok(format!(
                "{}: names {} of the matched group {} but not {}, whose cuts are drawn alike: \
                 name the group whole",
                given.text(i)?,
                joined(&shared, ", "),
                joined(&group, ", "),
                joined(group.difference(&named), ", ")
            ));
        }
    }
    Ok(String::new())
}

/// Why two-cut or cuts' mode `statement`, statement `i`, isn't stated with
/// the others: a via that another statement of two cuts names, or of
/// single cuts, which states it one cut; a second mode; "" if it can be
/// stated (`_cuts_problem`).
fn cuts_problem(
    given: &impl Given,
    checks: &mut Checks,
    i: usize,
    statement: &Stated,
) -> Result<String, Failure> {
    for k in 0..given.count() {
        if given.identical(k, i) || given.equal(k, i)? {
            continue;
        }
        let other = given.kind(k);
        if let Stated::CutChoices(_) = statement
            && other == Some(Kind::CutChoices)
        {
            return Ok(format!(
                "{}: the cuts' mode is stated already, by {}",
                given.text(i)?,
                given.text(k)?
            ));
        }
        if let Stated::TwoCuts(two) = statement
            && matches!(other, Some(Kind::TwoCuts | Kind::SingleCuts))
        {
            let at = match checks.record(given, k)? {
                Some(Stated::TwoCuts(other)) => other.at,
                Some(Stated::SingleCuts(other)) => other.at,
                _ => continue,
            };
            let named = both(&at, &two.at);
            if !named.is_empty() {
                return Ok(format!(
                    "{}: {} already named, by {}",
                    given.text(i)?,
                    joined(&named, " and "),
                    given.text(k)?
                ));
            }
        }
    }
    Ok(String::new())
}

/// Why side `statement`, statement `i`, isn't stated with the others: a
/// side of the same via's pads on the same layer of the same item's same
/// shape that another statement states otherwise, as the lowering holds
/// one side of a shape for a via's pads on a layer; "" if it can be stated
/// (`_side_problem`).
fn side_problem(
    given: &impl Given,
    checks: &mut Checks,
    i: usize,
    statement: &Sided,
) -> Result<String, Failure> {
    for k in 0..given.count() {
        if given.identical(k, i) || given.equal(k, i)? || given.kind(k) != Some(Kind::Sided) {
            continue;
        }
        let Some(Stated::Sided(other)) = checks.record(given, k)? else {
            continue;
        };
        if (&other.via, &other.layer, &other.other, other.shape)
            == (
                &statement.via,
                &statement.layer,
                &statement.other,
                statement.shape,
            )
        {
            return Ok(format!(
                "{}: the side is stated already, by {}",
                given.text(i)?,
                given.text(k)?
            ));
        }
    }
    Ok(String::new())
}

/// The first and last of `rows` (from the top down) that `statement` names,
/// or why it can't name them, in the words after the statement's text,
/// which its caller writes before them (`cleared_rows`): each is one of
/// `rows`, a row of transistors or taps, they stand next to each other, as
/// a group's rows do, and one is a row of transistors, whose diffusion the
/// span is of. [`NoRows`] where it names none.
pub fn cleared_rows(
    statement: &Cleared,
    rows: &[Row],
) -> Result<Result<(usize, usize), String>, NoRows> {
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    let index = |n: &str| names.iter().position(|m| *m == n);
    let unknown: Vec<&str> = (statement.rows.iter())
        .map(String::as_str)
        .filter(|n| index(n).is_none())
        .collect();
    if !unknown.is_empty() {
        return Ok(Err(format!(
            "no row named {}; the rows are {}",
            joined(&unknown, " or "),
            joined(&names, ", ")
        )));
    }
    let kind = |n: &str| index(n).and_then(|k| rows.get(k)).map(|r| r.kind);
    for (passive, one, several) in [
        (
            RowKind::Resistors,
            "a row of resistors",
            "rows of resistors",
        ),
        (
            RowKind::Capacitors,
            "a row of a capacitor",
            "rows of a capacitor each",
        ),
        (RowKind::Diodes, "a row of a diode", "rows of a diode each"),
    ] {
        let found: Vec<&str> = (statement.rows.iter())
            .map(String::as_str)
            .filter(|n| kind(n) == Some(passive))
            .collect();
        if !found.is_empty() {
            let what = if found.len() == 1 {
                format!("is {one}")
            } else {
                format!("are {several}")
            };
            return Ok(Err(format!(
                "{} {what}; it keeps rows of transistors and taps clear",
                joined(&found, " and ")
            )));
        }
    }
    let mut held: Vec<usize> = statement.rows.iter().filter_map(|n| index(n)).collect();
    held.sort();
    let (Some(&first), Some(&last)) = (held.first(), held.last()) else {
        return Err(NoRows);
    };
    let span = rows.get(first..=last).unwrap_or_default();
    let between: Vec<&str> = (span.iter())
        .map(|r| r.name.as_str())
        .filter(|n| !statement.rows.iter().any(|m| m == n))
        .collect();
    if !between.is_empty() {
        let is = if between.len() == 1 { "is" } else { "are" };
        return Ok(Err(format!(
            "its rows aren't next to each other, as {} {is} between them; name every row from \
             the first to the last",
            joined(&between, " and ")
        )));
    }
    if !span.iter().any(|r| r.kind == RowKind::Transistors) {
        return Ok(Err(
            "its rows hold no transistors, whose diffusion it keeps clear".to_string(),
        ));
    }
    Ok(Ok((first, last)))
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
