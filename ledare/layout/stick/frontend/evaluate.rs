// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each variant's values: its switches, and every formula's value
//! (stick_format.md, "Formulas", and "Each variant checks", its formulas).
//!
//! A variant is its parameters, a decoded message of the block's parameters
//! message, and its PDK. The crate `formulas` evaluates each formula there
//! (ledare/file_format/formulas/), and its [`Switches`] each switch; this
//! module evaluates the switches that the diagram's `when`s name, so which
//! entries exist, and each formula of the entries that exist.

use std::collections::BTreeSet;

use buffa_descriptor::reflect::DynamicMessage;
use formulas::{Diagnostic, Evaluator, Mismatch, Pdk, Values, When};

use crate::document::*;

#[cfg(test)]
#[path = "evaluate_tests.rs"]
mod tests;

/// Each switch's value in a variant, in each scope of the diagram: the
/// block's own layout's, and each subcell's, whose `when`s may name formulas
/// of its own (stick_format.md, "Subcells"). Where it is asked of an entry
/// without a scope, it answers for the block's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// The block's own layout's.
    block: formulas::Switches,
    /// Each subcell's, in the order of [`Document::subcells`].
    subcells: Vec<formulas::Switches>,
}

impl Switches {
    /// The block's own layout's switches.
    pub fn block(&self) -> &formulas::Switches {
        &self.block
    }

    /// The switches of the subcell at `index` in [`Document::subcells`].
    pub fn subcell(&self, index: usize) -> &formulas::Switches {
        &self.subcells[index]
    }

    /// The block's switch `name`'s value: `None` where it is unknown, or
    /// isn't a switch.
    pub fn get(&self, name: &str) -> Option<bool> {
        self.block.get(name)
    }

    /// Each of the block's switches, by name, and its value: `None` where it
    /// is unknown.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Option<bool>)> {
        self.block.iter()
    }

    /// Whether `when`, of the block's own layout, holds.
    pub fn holds(&self, when: &When) -> Option<bool> {
        self.block.holds(when)
    }

    /// Whether an entry of the block's own layout whose own `when` is `when`
    /// exists.
    pub fn exists(&self, when: Option<&When>) -> Option<bool> {
        self.block.exists(when)
    }
}

/// The switches that `layout`'s `when`s name.
fn names(layout: &Layout) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    walk_whens(layout, &mut |when| {
        names.extend(when.terms.iter().map(|term| term.switch.value.clone()));
    });
    names
}

/// Each switch's value in the variant of `parameters` on `pdk`, in each
/// scope: what `when`s name, so whether each entry exists. It never fails:
/// a switch that fails to evaluate is unknown, and [`evaluate`] says why.
/// A subcell's `when` names its own formula where it binds one, else the
/// file's.
pub fn switches(document: &Document, parameters: &DynamicMessage, pdk: Pdk) -> Switches {
    let Ok(mut evaluator) = Evaluator::new(&document.formulas, &document.schema, parameters, &pdk)
    else {
        return Switches {
            block: formulas::Switches::unknown(names(&document.layout)),
            subcells: document
                .subcells
                .iter()
                .map(|subcell| formulas::Switches::unknown(names(&subcell.layout)))
                .collect(),
        };
    };
    scoped_switches(document, &mut evaluator)
}

/// Each scope's switches, evaluated by `evaluator`, which it leaves in no
/// scope.
fn scoped_switches<'a>(document: &'a Document, evaluator: &mut Evaluator<'a>) -> Switches {
    let block = formulas::Switches::evaluate(evaluator, names(&document.layout));
    let mut subcells = Vec::new();
    for subcell in &document.subcells {
        evaluator.enter(&subcell.formulas);
        subcells.push(formulas::Switches::evaluate(
            evaluator,
            names(&subcell.layout),
        ));
    }
    evaluator.leave();
    Switches { block, subcells }
}

/// Every formula's value in the variant of `parameters` on `pdk`: each named
/// formula's of the file's top, and each formula's of the entries that exist
/// there, the block's own layout's and each subcell's that it calls there, in
/// its own scope. Or every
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
    let mut evaluator = Evaluator::new(&document.formulas, &document.schema, parameters, &pdk)
        .map_err(|mismatch| vec![refusal(document, mismatch)])?;
    let block = formulas::Switches::evaluate(&mut evaluator, names(&document.layout));
    for binding in &document.formulas {
        evaluator.named(&binding.name.value);
    }
    Walker {
        evaluator: &mut evaluator,
        switches: &block,
    }
    .layout(&document.layout);
    // Each subcell of the call tree in the variant, those that the block's
    // layout calls and those that each of them calls by its own switches,
    // in one entry of its own scope, whose formulas shadow the file's: its
    // switches, its formulas and its layout's, so that each of its formulas
    // is evaluated, and fails, once. A subcell whose call a `when` drops
    // isn't drawn in the variant, nor are those that it calls, so nothing
    // of them is evaluated there, their `require`s among it
    // (stick_format.md, "Subcells"). Each pass takes the subcells that the
    // passes before it reached, in the order of the file.
    let mut active = crate::parts::called(&document.layout, &block);
    let mut done: BTreeSet<String> = BTreeSet::new();
    while active.len() > done.len() {
        for subcell in &document.subcells {
            let name = &subcell.name.value;
            if !active.contains(name) || done.contains(name) {
                continue;
            }
            done.insert(name.clone());
            evaluator.enter(&subcell.formulas);
            let switches = formulas::Switches::evaluate(&mut evaluator, names(&subcell.layout));
            for binding in &subcell.formulas {
                evaluator.named(&binding.name.value);
            }
            Walker {
                evaluator: &mut evaluator,
                switches: &switches,
            }
            .layout(&subcell.layout);
            active.extend(crate::parts::called(&subcell.layout, &switches));
        }
        // A call of no subcell of the file, which reading refuses, can't
        // keep this from ending.
        active.retain(|name| document.subcell(name).is_some());
    }
    evaluator.leave();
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
    switches: &'e formulas::Switches,
}

impl Walker<'_, '_> {
    fn exists(&self, entry: &Entry) -> bool {
        self.switches.exists(entry.when.as_ref()) == Some(true)
    }

    fn formula<T>(&mut self, formula: &Formula<T>) {
        self.evaluator.position(&formula.node);
    }

    fn optional<T>(&mut self, formula: &Option<Formula<T>>) {
        if let Some(formula) = formula {
            self.formula(formula);
        }
    }

    fn layout(&mut self, layout: &Layout) {
        if let Some(iface) = &layout.interface {
            self.interface(iface);
        }
        self.optional(&layout.align);
        for frame in &layout.frames {
            // A frame that doesn't exist takes its entries with it, whose
            // formulas aren't evaluated, as an entry's that doesn't exist.
            if self.exists(&frame.thing.entry) {
                self.frame(&frame.thing);
            }
        }
        for strap in &layout.straps {
            self.strap(strap);
        }
        for statement in &layout.statements {
            self.statement(statement);
        }
    }

    fn interface(&mut self, iface: &Interface) {
        for entry in &iface.ports {
            if !self.exists(entry.entry()) {
                continue;
            }
            if let PortEntry::Port(port) = entry {
                match &port.body {
                    PortBody::Single(access) => self.access_expr(access),
                    PortBody::Sites { sites, .. } => {
                        for (_, access) in sites {
                            self.access_expr(access);
                        }
                    }
                }
            }
        }
        for (_, line) in &iface.landmarks {
            self.line_expr(line);
        }
        for g in &iface.guarantees {
            if !self.exists(&g.entry) {
                continue;
            }
            match &g.kind {
                GuaranteeKind::Abut { edges } => {
                    for edge in edges {
                        self.formula(edge);
                    }
                }
                GuaranteeKind::LineAt(spec) => {
                    self.line_expr(&spec.line);
                    self.formula(&spec.value);
                }
                GuaranteeKind::Continuable { along, to, .. } => {
                    if let Some(access) = along {
                        self.access_expr(access);
                    }
                    self.optional(to);
                }
                GuaranteeKind::Reaches { to, along, .. } => {
                    self.formula(to);
                    if let Some(access) = along {
                        self.access_expr(access);
                    }
                }
                GuaranteeKind::ReachesGroup { to, .. } => {
                    self.formula(to);
                }
            }
        }
    }

    fn access_expr(&mut self, expr: &AccessExpr) {
        match expr {
            AccessExpr::Run(_) | AccessExpr::Site { .. } => {}
            AccessExpr::EdgePart { edge, .. } | AccessExpr::RunAtEnd { edge, .. } => {
                self.formula(edge);
            }
            AccessExpr::BetweenJoins { first, last, .. } => {
                self.join_endpoint(first);
                self.join_endpoint(last);
            }
            AccessExpr::ContactSet(set) => self.contact_set(set),
            AccessExpr::Union { items, .. } => {
                for item in items {
                    self.access_expr(item);
                }
            }
        }
    }

    fn join_endpoint(&mut self, end: &JoinEndpoint) {
        match end {
            JoinEndpoint::Label(_) => {}
            JoinEndpoint::ContactSet(set) => self.contact_set(set),
            JoinEndpoint::Contacts { parts, .. } | JoinEndpoint::Gate { parts, .. } => {
                self.parts(parts);
            }
        }
    }

    fn line_expr(&mut self, expr: &LineExpr) {
        if let LineExpr::Midline { first, second, .. } = expr {
            if let MidlineSource::ContactSet(set) = first.as_ref() {
                self.contact_set(set);
            }
            if let Some(sec) = second
                && let MidlineSource::ContactSet(set) = sec.as_ref()
            {
                self.contact_set(set);
            }
        }
    }

    fn frame(&mut self, frame: &Frame) {
        for entry in &frame.columns {
            if let ColumnsEntry::Column(column) = entry {
                let column = &column.thing;
                if self.exists(&column.entry) {
                    if let Some(over) = &column.centred_on {
                        self.contact_set(over);
                    }
                    self.optional(&column.layer);
                    self.optional(&column.width);
                    self.optional(&column.to);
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
                        self.formula(&row.tap);
                        self.turned(&row.turned);
                    }
                }
                RowsEntry::Diodes(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        self.rail(&row.body.thing);
                    }
                }
                RowsEntry::Cells(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        match &row.of {
                            CellsOf::Pattern {
                                pattern,
                                mirrored,
                                turned,
                            } => {
                                self.formula(pattern);
                                self.optional(mirrored);
                                self.turned(turned);
                            }
                            CellsOf::One {
                                mirrored, turned, ..
                            } => {
                                self.optional(mirrored);
                                self.optional(turned);
                            }
                        }
                        for track in row.above.iter().chain(&row.below) {
                            self.track(&track.thing);
                        }
                    }
                }
                RowsEntry::Capacitors(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        self.formula(&row.contacts);
                        self.turned(&row.turned);
                    }
                }
                RowsEntry::CapacitorUnits(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        self.formula(&row.legs);
                        self.turned(&row.turned);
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

    /// A row's `turned`: a list's formula, or each of a dict's turns.
    fn turned(&mut self, turned: &Option<Turned>) {
        match turned {
            Some(Turned::Halves(formula)) => self.formula(formula),
            Some(Turned::Angles { turns, .. }) => {
                for (_, angle) in turns {
                    self.formula(angle);
                }
            }
            None => {}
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
                RailJoin::Gate(gate) => {
                    self.optional(&gate.cuts);
                    self.optional(&gate.head_cuts);
                }
            }
        }
        self.optional(&rail.contact_rows);
        self.optional(&rail.width);
        self.optional(&rail.cuts);
        self.optional(&rail.to);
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
                            self.optional(&contacts.continues);
                            self.parts(&contacts.parts);
                        }
                        Join::Gate(gate) => {
                            self.optional(&gate.cuts);
                            self.optional(&gate.head_cuts);
                            self.parts(&gate.parts);
                        }
                    }
                }
            }
            self.optional(&wire.layer);
            self.optional(&wire.cuts);
            self.optional(&wire.to);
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
                    StrapJoin::Contacts(contacts) => {
                        self.optional(&contacts.cuts);
                        self.optional(&contacts.continues);
                    }
                    StrapJoin::Gate(gate) => {
                        self.optional(&gate.cuts);
                        self.optional(&gate.head_cuts);
                    }
                }
            }
        }
        self.optional(&strap.layer);
        self.optional(&strap.cuts);
        self.optional(&strap.width);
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
            StatementKind::AllowMinSpace { nets, layers }
            | StatementKind::NoWidening { nets, layers }
            | StatementKind::NoEndPads { nets, layers, .. } => {
                self.optional(nets);
                self.optional(layers);
            }
            StatementKind::KeepClear { .. } => {}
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
            StatementKind::Require { test } => {
                self.evaluator
                    .require(&test.node, statement.entry.why.as_ref());
            }
            StatementKind::SingleCuts { nets } => self.formula(nets),
            StatementKind::LeftToRight { layers, .. }
            | StatementKind::TopToBottom { layers, .. } => {
                self.optional(layers);
            }
            StatementKind::LeftToRightOfContacts { contacts, .. } => self.contact_set(contacts),
            StatementKind::LeastGap { length, .. }
            | StatementKind::ExactGap { length, .. }
            | StatementKind::MaxCentreDistance { length, .. } => {
                self.formula(length);
            }
            // Whole sets and rows, which have no counts and no formulas.
            StatementKind::Meet { .. }
            | StatementKind::LineUp { .. }
            | StatementKind::ExcludeFill { .. } => {}
            StatementKind::AlignLines { lines } => {
                for line in lines {
                    self.line_expr(line);
                }
            }
            StatementKind::LineAt(spec) => {
                self.line_expr(&spec.line);
                self.formula(&spec.value);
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
    if let Some(iface) = &layout.interface {
        for port in &iface.ports {
            entry(port.entry());
        }
        for g in &iface.guarantees {
            entry(&g.entry);
        }
        for c in &iface.requires_from_parent {
            entry(&c.entry);
        }
    }
    fn track(track: &Track, entry: &mut impl FnMut(&Entry)) {
        entry(&track.entry);
        for wire in &track.wires {
            entry(&wire.thing.entry);
        }
    }
    for frame in &layout.frames {
        entry(&frame.thing.entry);
        for column in &frame.thing.columns {
            match column {
                ColumnsEntry::Column(column) => entry(&column.thing.entry),
                ColumnsEntry::LeftEnd(ends) | ColumnsEntry::RightEnd(ends) => entry(&ends.entry),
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
                RowsEntry::Diodes(row) => {
                    entry(&row.thing.entry);
                    entry(&row.thing.body.thing.entry);
                }
                RowsEntry::Capacitors(row) => entry(&row.thing.entry),
                RowsEntry::CapacitorUnits(row) => entry(&row.thing.entry),
                RowsEntry::Cells(row) => {
                    entry(&row.thing.entry);
                    for t in row.thing.above.iter().chain(&row.thing.below) {
                        track(&t.thing, &mut entry);
                    }
                }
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
