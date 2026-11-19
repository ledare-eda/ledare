//! Each variant's values: its switches, and every formula's value
//! (stick_format.md, "Formulas", and "Each variant checks", its formulas).
//!
//! A variant is its parameters, a decoded message of the block's parameters
//! message, and its PDK. The crate `formulas` evaluates each formula there
//! (ledare/file_format/formulas/); this module evaluates the switches, so
//! which entries exist, and each formula of the entries that exist.

use std::collections::{BTreeMap, BTreeSet};

use buffa_descriptor::reflect::DynamicMessage;
use formulas::{Diagnostic, Evaluated, Evaluator, Mismatch, Pdk, Value, Values};

use crate::document::*;

/// Each switch's value in a variant, and so each entry's presence. A switch
/// is a formula of type `Bool` that a `when` names (stick_format.md,
/// "Switches"). One that fails to evaluate is unknown, and its failure is
/// [`evaluate`]'s diagnostic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    values: BTreeMap<String, Option<bool>>,
}

impl Switches {
    /// The switch `name`'s value: `None` where it is unknown, or isn't a
    /// switch.
    pub fn get(&self, name: &str) -> Option<bool> {
        self.values.get(name).copied().flatten()
    }

    /// Each switch, by name, and its value: `None` where it is unknown.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Option<bool>)> {
        self.values
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
    }

    /// Whether `when` holds: `None` where it is unknown, as a switch that it
    /// needs is.
    pub fn holds(&self, when: &When) -> Option<bool> {
        let mut known = true;
        for term in &when.terms {
            match self.get(&term.switch.value) {
                Some(value) if value == term.negated => return Some(false),
                Some(_) => {}
                None => known = false,
            }
        }
        known.then_some(true)
    }

    /// Whether an entry exists, by its own `when`: `None` where it is
    /// unknown. An entry within another, a wire of a track or a track of a
    /// row, exists only where the other does too.
    pub fn exists(&self, entry: &Entry) -> Option<bool> {
        entry
            .when
            .as_ref()
            .map_or(Some(true), |when| self.holds(when))
    }
}

/// Each switch's value in the variant of `parameters` on `pdk`: what `when`s
/// name, so whether each entry exists. It never fails: a switch that fails to
/// evaluate is unknown, and [`evaluate`] says why.
pub fn switches(document: &Document, parameters: &DynamicMessage, pdk: Pdk) -> Switches {
    let mut names = BTreeSet::new();
    walk_whens(&document.layout, &mut |when| {
        names.extend(when.terms.iter().map(|term| term.switch.value.clone()));
    });
    let Ok(mut evaluator) = Evaluator::new(&document.formulas, &document.schema, parameters, &pdk)
    else {
        return Switches {
            values: names.into_iter().map(|name| (name, None)).collect(),
        };
    };
    let values = names
        .into_iter()
        .map(|name| {
            let value = match evaluator.named(&name) {
                Some(Evaluated {
                    value: Value::Bool(value),
                    ..
                }) => Some(value),
                _ => None,
            };
            (name, value)
        })
        .collect();
    Switches { values }
}

/// Every formula's value in the variant of `parameters` on `pdk`: each named
/// formula's, and each formula's of the entries that exist there. Or every
/// formula that fails in it, each a diagnostic at its place: a `require`
/// that doesn't hold, with its `why` and the values of the parameters that
/// it reads; `//` or `%` by zero; a result beyond 64-bit integers; a length
/// that is unset, or in µm not a whole number of nm; an enum's number that
/// its enum doesn't name.
///
/// A diagnostic doesn't know the variant's name, which the caller gives it:
/// its `variants` are empty.
///
/// A keyword's `None` is as if it weren't written, so where a keyword that
/// may be left out (`F<T>? = default`) is `None`, its default holds; and a
/// statement whose `F<T?>` with no default is `None`, a `width`'s value or a
/// gap's length, doesn't exist in the variant (stick_format.md,
/// "Signatures"). The defaults are the reader's of the values.
pub fn evaluate(
    document: &Document,
    parameters: &DynamicMessage,
    pdk: Pdk,
) -> Result<Values, Vec<Diagnostic>> {
    let switches = switches(document, parameters, pdk.clone());
    let mut evaluator = Evaluator::new(&document.formulas, &document.schema, parameters, &pdk)
        .map_err(|mismatch| vec![refusal(document, mismatch)])?;
    for binding in &document.formulas {
        evaluator.named(&binding.name.value);
    }
    let mut walker = Walker {
        evaluator: &mut evaluator,
        switches: &switches,
    };
    walker.layout(&document.layout);
    evaluator.finish()
}

/// Why a variant isn't one of the diagram's block, a diagnostic of no place.
fn refusal(document: &Document, mismatch: Mismatch) -> Diagnostic {
    let schema = &document.schema;
    let message = match mismatch {
        Mismatch::Parameters { given } => format!(
            "the parameters are a `{given}`, where the diagram's block's are a `{}`",
            schema.parameters()
        ),
        Mismatch::Pdk { given } => {
            let pdks: Vec<&str> = schema.pdks().iter().map(Pdk::as_str).collect();
            format!(
                "the diagram's block has no PDK {:?}: its PDKs are {}",
                given.as_str(),
                pdks.join(", ")
            )
        }
    };
    Diagnostic::new(Span::default(), message)
}

/// Visits each formula of the entries that exist.
struct Walker<'e, 'a> {
    evaluator: &'e mut Evaluator<'a>,
    switches: &'e Switches,
}

impl Walker<'_, '_> {
    fn exists(&self, entry: &Entry) -> bool {
        self.switches.exists(entry) == Some(true)
    }

    fn formula<T>(&mut self, formula: &Formula<T>) {
        self.evaluator.position(&formula.node);
    }

    fn optional<T>(&mut self, formula: &Option<Formula<T>>) {
        if let Some(formula) = formula {
            self.formula(formula);
        }
    }

    fn pin<T, K>(&mut self, pin: &Option<Pin<T, K>>) {
        if let Some(Pin::Formula(formula)) = pin {
            self.formula(formula);
        }
    }

    fn layout(&mut self, layout: &Layout) {
        self.optional(&layout.align);
        for frame in &layout.frames {
            self.frame(&frame.thing);
        }
        for strap in &layout.straps {
            self.strap(strap);
        }
        for statement in &layout.statements {
            self.statement(statement);
        }
    }

    fn frame(&mut self, frame: &Frame) {
        for entry in &frame.columns {
            if let ColumnsEntry::Column(column) = entry {
                let column = &column.thing;
                if self.exists(&column.entry) {
                    if let Some(over) = &column.over {
                        self.contact_set(over);
                    }
                    self.optional(&column.layer);
                    self.optional(&column.to);
                    self.pin(&column.pin);
                }
            }
        }
        for entry in &frame.rows {
            match entry {
                RowsEntry::Row(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        for track in row.above.iter().chain(&row.below) {
                            self.track(&track.thing);
                        }
                        self.formula(&row.sd);
                        self.optional(&row.dummies);
                        self.optional(&row.butted);
                    }
                }
                RowsEntry::Resistors(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        self.rail(&row.body.thing);
                        self.optional(&row.turned);
                    }
                }
                RowsEntry::Capacitors(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        self.formula(&row.contacts);
                        self.optional(&row.turned);
                    }
                }
                RowsEntry::Rail(rail) => self.rail(&rail.thing),
                RowsEntry::Track(track) => self.track(&track.thing),
            }
        }
        for strap in &frame.straps {
            self.strap(strap);
        }
        for symmetry in &frame.symmetry {
            if let SymmetryKind::HalfTurn {
                about: Some(about), ..
            } = &symmetry.kind
                && self.exists(&symmetry.entry)
            {
                self.contact_set(&about.a);
                self.contact_set(&about.b);
            }
        }
    }

    /// The counts of `set`'s parts.
    fn contact_set(&mut self, set: &ContactSet) {
        self.parts(&set.parts);
    }

    /// The counts of parts of a set.
    fn parts(&mut self, parts: &[Part]) {
        for part in parts {
            self.optional(&part.n);
        }
    }

    fn rail(&mut self, rail: &Rail) {
        if !self.exists(&rail.entry) {
            return;
        }
        for join in &rail.joins {
            match join {
                RailJoin::Column(_) => {}
                RailJoin::Via(via) => self.optional(&via.thing.cuts),
                RailJoin::Contacts(contacts) => self.optional(&contacts.cuts),
            }
        }
        self.optional(&rail.contact_rows);
        self.optional(&rail.width);
        self.optional(&rail.cuts);
        self.optional(&rail.to);
        self.pin(&rail.pin);
    }

    fn track(&mut self, track: &Track) {
        if !self.exists(&track.entry) {
            return;
        }
        for wire in &track.wires {
            let wire = &wire.thing;
            if !self.exists(&wire.entry) {
                continue;
            }
            for item in &wire.joins {
                let joins = match item {
                    Item::One(join) => std::slice::from_ref(join),
                    Item::Group(group) => group.joins.as_slice(),
                };
                for join in joins {
                    match join {
                        Join::Column(_) | Join::End(_) => {}
                        Join::Via(via) => self.optional(&via.thing.cuts),
                        Join::Contacts(contacts) => {
                            self.optional(&contacts.cuts);
                            self.parts(&contacts.parts);
                        }
                        Join::Gate(gate) => {
                            self.optional(&gate.cuts);
                            self.parts(&gate.parts);
                        }
                    }
                }
            }
            self.optional(&wire.layer);
            self.optional(&wire.cuts);
            self.optional(&wire.to);
            self.pin(&wire.pin);
        }
    }

    fn strap(&mut self, strap: &Strap) {
        if !self.exists(&strap.entry) {
            return;
        }
        for item in &strap.joins {
            let joins = match item {
                Item::One(join) => std::slice::from_ref(join),
                Item::Group(group) => group.joins.as_slice(),
            };
            for join in joins {
                match join {
                    StrapJoin::Name(_) => {}
                    StrapJoin::Via(via) => self.optional(&via.thing.cuts),
                    StrapJoin::Contacts(contacts) => self.optional(&contacts.cuts),
                    StrapJoin::Gate(gate) => self.optional(&gate.cuts),
                }
            }
        }
        self.optional(&strap.layer);
        self.optional(&strap.cuts);
    }

    fn statement(&mut self, statement: &Statement) {
        if !self.exists(&statement.entry) {
            return;
        }
        match &statement.kind {
            StatementKind::Spacing { a, b, times } => {
                self.formula(a);
                self.formula(b);
                self.formula(times);
            }
            StatementKind::LeastSpaces { nets, layers } => {
                self.optional(nets);
                self.optional(layers);
            }
            StatementKind::Clear { .. } | StatementKind::CutChoices { .. } => {}
            StatementKind::SameMetal { devices, coverage } => {
                self.formula(devices);
                self.formula(coverage);
            }
            StatementKind::Width {
                nets,
                value,
                layers,
            } => {
                self.formula(nets);
                self.formula(value);
                self.optional(layers);
            }
            StatementKind::Shield { net, by } => {
                self.formula(net);
                self.formula(by);
            }
            StatementKind::AllowUnrelatedConductors { devices } => self.formula(devices),
            StatementKind::Abut { edges } => {
                for edge in edges {
                    self.formula(edge);
                }
            }
            StatementKind::PinsAt { pins } => self.formula(pins),
            StatementKind::Require { test } => {
                self.evaluator
                    .require(&test.node, statement.entry.why.as_ref());
            }
            StatementKind::SingleCuts { nets } => self.formula(nets),
            StatementKind::LeftOf { layers, .. } | StatementKind::Above { layers, .. } => {
                self.optional(layers);
            }
            StatementKind::LeftOfContacts { contacts, .. } => self.contact_set(contacts),
            StatementKind::LeastGap { length, .. } | StatementKind::ExactGap { length, .. } => {
                self.formula(length);
            }
        }
    }
}

/// Calls `visit` on each `when` of the layout.
fn walk_whens(layout: &Layout, visit: &mut impl FnMut(&When)) {
    let mut entry = |entry: &Entry| {
        if let Some(when) = &entry.when {
            visit(when);
        }
    };
    fn track(track: &Track, entry: &mut impl FnMut(&Entry)) {
        entry(&track.entry);
        for wire in &track.wires {
            entry(&wire.thing.entry);
        }
    }
    for frame in &layout.frames {
        for column in &frame.thing.columns {
            if let ColumnsEntry::Column(column) = column {
                entry(&column.thing.entry);
            }
        }
        for row in &frame.thing.rows {
            match row {
                RowsEntry::Row(row) => {
                    entry(&row.thing.entry);
                    for t in row.thing.above.iter().chain(&row.thing.below) {
                        track(&t.thing, &mut entry);
                    }
                }
                RowsEntry::Resistors(row) => {
                    entry(&row.thing.entry);
                    entry(&row.thing.body.thing.entry);
                }
                RowsEntry::Capacitors(row) => entry(&row.thing.entry),
                RowsEntry::Rail(rail) => entry(&rail.thing.entry),
                RowsEntry::Track(t) => track(&t.thing, &mut entry),
            }
        }
        for strap in &frame.thing.straps {
            entry(&strap.entry);
        }
        for symmetry in &frame.thing.symmetry {
            entry(&symmetry.entry);
        }
    }
    for strap in &layout.straps {
        entry(&strap.entry);
    }
    for statement in &layout.statements {
        entry(&statement.entry);
    }
}
