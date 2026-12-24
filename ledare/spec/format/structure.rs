// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A model's structure, which the checker holds every model to before it
//! checks its meaning: a GUI edits the proto without a file, so the checker
//! trusts no reader. Each name is of its kind and once among its siblings,
//! a bench's fixtures and measurements of one namespace, a file's formulas
//! bound once at its top, beside a bench's fixtures, and each bare name of
//! one thing in its file, so that no fixture's parameter or test's measure
//! is named as a formula; a bench's formulas are values, and each of a
//! spec's of the kind that its file reads it as; each oneof is set,
//! and each count, reason, doc and name that the printer writes
//! bare, and the model's canonical text's length, is one that a file could
//! write, in the reader's words (names.rs), so that a model and a file are
//! refused alike.

use std::collections::BTreeSet;

use quantity::evaluator::{Binary, Node};

use crate::diagnostic::{At, Diagnostic, File};
use crate::expression;
use crate::model::{
    Argument, Axis, AxisNames, Bench, ConditionOverride, Conditions, Expectation, Expression,
    FixtureUse, Formula, Place, Reason, Reference, Spec, argument, axis, expectation, formula,
    label, measure, monte_carlo, wire_step,
};
use crate::names::{self, Key, LEAST_SAMPLES};
use crate::print;

/// A look's structure, with this module's checks (proposals/done/looks.md, step
/// 3).
#[path = "look_structure.rs"]
mod look_structure;

pub(crate) use look_structure::{ablates, look};

struct Structure {
    file: File,
    diagnostics: Vec<Diagnostic>,
}

impl Structure {
    fn error(&mut self, place: &Place, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::new(self.file, At::of(place), message));
    }

    /// That `items`, the keys of `what`, are each of `key`'s kind, where it
    /// has one, and each once; `quoted` where a file writes them as strings,
    /// a dict's keys, not bare, as a formula's names.
    fn keys<'m>(
        &mut self,
        what: &str,
        key: Option<Key>,
        quoted: bool,
        items: impl IntoIterator<Item = (&'m str, &'m Place)>,
    ) {
        let mut seen: Vec<&str> = Vec::new();
        for (name, place) in items {
            if let Some(key) = key
                && let Some(why) = names::refusal(name, what, key, quoted)
            {
                self.error(place, why);
            } else if seen.contains(&name) {
                self.error(place, names::twice(what, name));
            }
            seen.push(name);
        }
    }

    /// That `items`, a call's keywords, are each an identifier, as the
    /// printer writes them bare, and given once, in the reader's words.
    fn keywords<'m>(&mut self, items: impl IntoIterator<Item = (&'m str, &'m Place)>) {
        let mut seen: Vec<&str> = Vec::new();
        for (name, place) in items {
            if let Some(why) = names::identifier_refusal(name) {
                self.error(place, why);
            } else if seen.contains(&name) {
                self.error(place, names::given_twice(name));
            }
            seen.push(name);
        }
    }

    /// That `name`, at `place`, which the printer writes bare, a reference
    /// or a type, is an identifier that reads as itself.
    fn identifier(&mut self, place: &Place, name: &str) {
        if let Some(why) = names::identifier_refusal(name) {
            self.error(place, why);
        }
    }

    /// A fixture's use, wherever it is: an instance's, a DC state's or an
    /// activity's, its fixture's name an identifier, each of its
    /// parameters given once.
    fn fixture_use(&mut self, used: &FixtureUse) {
        self.identifier(&used.fixture.place, &used.fixture.name);
        self.keywords(used.parameters.iter().map(|b| (b.name.as_str(), &*b.place)));
    }

    /// That `expectation`'s value is one of its forms: a value, a map of
    /// a measure's figures that `each` reads, or `each`'s entries, a dict
    /// written in the file, each key a name, once, and at least one, in
    /// the reader's words, or `worst(...)`, `sum(...)`, `greatest(...)`,
    /// `least(...)`, `peak_to_peak(...)` or `greatest_to_least_ratio(...)` of
    /// one path across a collection.
    fn each(&mut self, expectation: &Expectation) {
        let place = &expectation.place;
        let valued = expectation.value.as_option().is_some();
        if !expectation.each && bounds(expectation).iter().any(|bound| bound.each) {
            self.error(place, names::EACH_LIMIT_ALONE);
        }
        let has_new_reduction = expectation.greatest
            || expectation.least
            || expectation.peak_to_peak
            || expectation.greatest_to_least_ratio;
        let has_reduction = expectation.sum || has_new_reduction;
        if !has_new_reduction {
            if expectation.each && expectation.every {
                self.error(
                    place,
                    "an expectation's value is each(...)'s figures or worst(...)'s, not both: unset each or every",
                );
            }
            if expectation.sum && (expectation.each || expectation.every) {
                self.error(
                    place,
                    "an expectation's value is sum(...)'s one figure, or each(...)'s or worst(...)'s several, not both: unset sum, or each and every",
                );
            }
        } else {
            let forms: Vec<&str> = [
                (expectation.each, "each"),
                (expectation.every, "every"),
                (expectation.sum, "sum"),
                (expectation.greatest, "greatest"),
                (expectation.least, "least"),
                (expectation.peak_to_peak, "peak_to_peak"),
                (
                    expectation.greatest_to_least_ratio,
                    "greatest_to_least_ratio",
                ),
            ]
            .into_iter()
            .filter_map(|(set, name)| set.then_some(name))
            .collect();
            if forms.len() > 1 {
                self.error(
                    place,
                    format!(
                        "an expectation's value takes at most one collection form, not {}: keep one",
                        crate::diagnostic::listed(&forms)
                    ),
                );
            }
        }
        if expectation.every && !expectation.entries.is_empty() {
            self.error(
                place,
                "worst(...) reads a path across a collection, its value, and no entries: unset the entries",
            );
        }
        for (set, word) in [
            (expectation.sum, "sum"),
            (expectation.greatest, "greatest"),
            (expectation.least, "least"),
            (expectation.peak_to_peak, "peak_to_peak"),
            (
                expectation.greatest_to_least_ratio,
                "greatest_to_least_ratio",
            ),
        ] {
            if set && !expectation.entries.is_empty() {
                self.error(
                    place,
                    format!(
                        "{word}(...) reads a path across a collection, its value, and no entries: unset the entries"
                    ),
                );
            }
        }
        match (expectation.each, expectation.entries.is_empty(), valued) {
            (false, false, _) if !expectation.every && !has_reduction => self.error(
                place,
                "an expectation's entries are each({...})'s figures, which each marks: set each, or state the value",
            ),
            (true, false, true) => self.error(
                place,
                "an expectation of each({...})'s figures has its entries for its value: unset the value",
            ),
            (true, true, false) => self.error(place, names::EACH_EMPTY),
            _ => {}
        }
        self.keys(
            names::EACH_DICT,
            Some(Key::Name),
            true,
            expectation
                .entries
                .iter()
                .map(|entry| (entry.name.as_str(), &*entry.place)),
        );
        for entry in &expectation.entries {
            if entry.value.as_option().is_none() {
                self.error(
                    &entry.place,
                    format!("{}'s figure {} has no value", names::EACH_DICT, entry.name),
                );
            }
        }
    }

    /// That a reduction over conditions' axes, `over` and `per`, of an entry
    /// at `place` that is `greatest(...)`, `least(...)`, `peak_to_peak(...)`
    /// or `greatest_to_least_ratio(...)` where `reduced`, stand beside one of
    /// them alone,
    /// `per` beside `over`, each of one name or more or a formula's name, and
    /// each name an axis's, in the reader's words.
    fn over(
        &mut self,
        place: &Place,
        reduced: bool,
        over: Option<&AxisNames>,
        per: Option<&AxisNames>,
    ) {
        if (over.is_some() || per.is_some()) && !reduced {
            self.error(
                place,
                "over and per are a reduction over the test's conditions, greatest(...), least(...), peak_to_peak(...) or greatest_to_least_ratio(...): set one of them, or unset over and per",
            );
        }
        if per.is_some() && over.is_none() {
            self.error(place, names::PER_ALONE);
        }
        for (keyword, axes) in [("over", over), ("per", per)] {
            let Some(axes) = axes else {
                continue;
            };
            match axes.formula.as_option() {
                Some(formula) => {
                    self.identifier(&formula.place, &formula.name);
                    if !axes.names.is_empty() {
                        self.error(
                            place,
                            format!(
                                "{keyword} names its axes written in place or by a formula, not both: unset its names or its formula"
                            ),
                        );
                    }
                }
                None if axes.names.is_empty() => {
                    self.error(place, names::axis_names_empty(keyword));
                }
                None => {}
            }
            for name in &axes.names {
                if let Some(why) = names::refusal(&name.name, "an axis", Key::Name, true) {
                    self.error(&name.place, why);
                }
            }
        }
    }

    /// What the reader refuses of the model as the format writes it, each at
    /// its expression's place (print.rs, `faults`): so that the model prints
    /// as a text that reads.
    fn canonical(&mut self, faults: Vec<(Place, String)>) {
        for (place, message) in faults {
            self.error(&place, message);
        }
    }

    /// That `value`, `what` of a condition, is finite.
    fn number(&mut self, place: &Place, value: f64, what: &str) {
        if let Some(why) = names::number_refusal(value, what) {
            self.error(place, why);
        }
    }

    /// That `doc`, an entry's at `place`, is none or isn't blank.
    fn doc(&mut self, place: &Place, doc: &str) {
        if !doc.is_empty()
            && let Some(why) = names::doc_refusal(doc)
        {
            self.error(place, why);
        }
    }

    /// That `formulas`, a file's, are each named as a name is, bound once,
    /// and bind a value, or, where `conditions`, of a spec's, a product of
    /// conditions or a dict by key, of keys each once and at least one;
    /// each of the kind that its file reads it as: conditions
    /// where it calls an axis or names a formula of conditions above it, a
    /// value elsewhere (read.rs, `is_conditions`).
    fn formulas(&mut self, formulas: &[Formula], conditions: bool) {
        self.keys(
            "formulas",
            Some(Key::Name),
            false,
            formulas.iter().map(|f| (f.name.as_str(), &*f.place)),
        );
        let of_conditions = |above: &[Formula], name: &str| {
            above.iter().any(|bound| {
                bound.name == name && matches!(bound.value, Some(formula::Value::Conditions(_)))
            })
        };
        for (index, bound) in formulas.iter().enumerate() {
            let above = &formulas[..index];
            match &bound.value {
                None => self.error(
                    &bound.place,
                    format!("formula {} binds nothing", bound.name),
                ),
                Some(formula::Value::Expression(expression)) => {
                    // A value whose sum or product names a formula of
                    // conditions above it reads as conditions.
                    let Ok(converted) = expression::tree(expression, false) else {
                        continue;
                    };
                    let mut factors = vec![&converted.tree];
                    while let Some(factor) = factors.pop() {
                        match &factor.node {
                            Node::Binary(Binary::Multiply | Binary::Add, left, right) => {
                                factors.push(left);
                                factors.push(right);
                            }
                            Node::Name(path)
                                if path.len() == 1 && of_conditions(above, &path[0]) =>
                            {
                                self.error(
                                    &bound.place,
                                    format!(
                                        "{} names {}, a formula of conditions above it, as a factor or a term, so its file reads it as conditions: bind it as conditions",
                                        bound.name, path[0]
                                    ),
                                );
                                break;
                            }
                            _ => {}
                        }
                    }
                }
                Some(formula::Value::Table(table)) => {
                    if table.cases.is_empty() {
                        self.error(&bound.place, names::TABLE_EMPTY);
                    }
                    let mut seen: Vec<f64> = Vec::new();
                    for case in &table.cases {
                        if let Some(why) = names::number_refusal(case.key, "a table's key") {
                            self.error(&case.place, why);
                        } else if seen.contains(&case.key) {
                            self.error(&case.place, names::table_twice(case.key));
                        }
                        seen.push(case.key);
                    }
                }
                Some(formula::Value::Axes(_)) if !conditions => {
                    self.error(&bound.place, names::axes_in_bench(&bound.name));
                }
                Some(formula::Value::Axes(axes)) => {
                    if axes.names.is_empty() {
                        self.error(&bound.place, names::AXES_FORMULA_EMPTY);
                    }
                    for name in &axes.names {
                        if let Some(why) = names::refusal(&name.name, "an axis", Key::Name, true) {
                            self.error(&name.place, why);
                        }
                    }
                }
                Some(formula::Value::Keyed(_)) if !conditions => {
                    self.error(&bound.place, names::keyed_in_bench(&bound.name));
                }
                Some(formula::Value::Keyed(keyed)) => {
                    if keyed.entries.is_empty() {
                        self.error(&bound.place, names::KEYED_EMPTY);
                    }
                    self.keys(
                        names::KEYED_DICT,
                        Some(Key::Map),
                        true,
                        keyed
                            .entries
                            .iter()
                            .map(|entry| (entry.name.as_str(), &*entry.place)),
                    );
                }
                Some(formula::Value::Conditions(_)) if !conditions => self.error(
                    &bound.place,
                    format!(
                        "{} binds conditions, which a bench has none of: a spec's tests read conditions",
                        bound.name
                    ),
                ),
                Some(formula::Value::Conditions(product)) => {
                    self.sum(&bound.place, &product.axes, &product.added);
                    let every = product
                        .axes
                        .iter()
                        .chain(product.added.iter().flat_map(|added| &added.axes));
                    let read = every.into_iter().any(|found| match &found.kind {
                        Some(axis::Kind::Formula(name)) => of_conditions(above, &name.name),
                        _ => true,
                    });
                    if !read {
                        self.error(
                            &bound.place,
                            format!(
                                "a formula of conditions calls an axis or names a formula of conditions above it, as pvt = corners() * temperatures(-40, 27, 125): {} does neither, and would read as a formula of a value",
                                bound.name
                            ),
                        );
                    }
                }
            }
        }
    }

    /// That a sum of products of conditions, at `place`, its first product
    /// `axes` and those that it adds, `added`, writes as it reads: each
    /// product's axes, each product that it adds of one axis or more and
    /// of none of its own, after a first of one or more.
    fn sum(&mut self, place: &Place, axes: &[Axis], added: &[Conditions]) {
        self.axes(axes);
        if axes.is_empty() && !added.is_empty() {
            self.error(
                place,
                "a sum of conditions starts with a product of one axis or more, and its first is empty: none is the nominal condition, which adds no products",
            );
        }
        for product in added {
            if product.axes.is_empty() {
                self.error(
                    place,
                    "a sum of conditions adds products of one axis or more, and one that it adds is empty",
                );
            }
            if !product.added.is_empty() {
                self.error(
                    place,
                    "a product that a sum of conditions adds adds none of its own: write each in the sum, a * b + c + d",
                );
            }
            self.axes(&product.axes);
        }
    }

    /// That a bare name of `kind`, `name` at `place`, isn't a formula's of
    /// `formulas`: one bare name means one thing in a file.
    fn unshadowed(&mut self, formulas: &[Formula], name: &str, place: &Place, kind: &str) {
        if formulas.iter().any(|bound| bound.name == name) {
            self.error(
                place,
                format!(
                    "{name} is a formula and {kind}: one bare name means one thing in a file, so name them apart"
                ),
            );
        }
    }

    /// That `axes`, a product of conditions, each has its kind, each of
    /// numbers a value or more, each finite, and each formula named as one.
    fn axes(&mut self, axes: &[Axis]) {
        for condition in axes {
            match &condition.kind {
                None => self.error(&condition.place, "an axis of conditions has no kind"),
                Some(axis::Kind::Temperatures(numbers)) | Some(axis::Kind::Supplies(numbers))
                    if numbers.values.is_empty() =>
                {
                    self.error(
                        &condition.place,
                        "an axis of numbers takes one value or more",
                    );
                }
                Some(axis::Kind::Temperatures(numbers)) => {
                    for value in &numbers.values {
                        self.number(&condition.place, *value, names::TEMPERATURE);
                    }
                }
                Some(axis::Kind::Supplies(numbers)) => {
                    for value in &numbers.values {
                        self.number(&condition.place, *value, names::SUPPLY);
                    }
                }
                Some(axis::Kind::Formula(name)) => self.identifier(&name.place, &name.name),
                Some(axis::Kind::Sweep(sweep)) => {
                    if let Some(why) = names::axis_refusal(&sweep.name.name) {
                        self.error(&sweep.name.place, why);
                    }
                    if sweep.values.is_empty() {
                        self.error(
                            &condition.place,
                            "an axis of the block's own takes one value or more",
                        );
                    }
                    // Each value a quantity written in place, as the reader
                    // reads one; one that doesn't convert is the checker's to
                    // refuse, as any expression is.
                    for value in &sweep.values {
                        if expression::tree(value, false).is_ok()
                            && let Err((_, why)) = expression::written_quantity(value)
                        {
                            self.error(&value.place, why);
                        }
                    }
                }
                Some(axis::Kind::Points(points)) => {
                    if let Some(why) = names::axis_refusal(&points.name.name) {
                        self.error(&points.name.place, why);
                    }
                    if points.columns.is_empty() {
                        self.error(&condition.place, names::POINTS_COLUMNS_EMPTY);
                    }
                    let mut seen = BTreeSet::new();
                    for column in &points.columns {
                        if let Some(why) = names::column_refusal(&column.name) {
                            self.error(&column.place, why);
                        }
                        if !seen.insert(column.name.as_str()) {
                            self.error(&column.place, names::points_column_twice(&column.name));
                        }
                    }
                    if points.rows.is_empty() {
                        self.error(&condition.place, names::POINTS_ROWS_EMPTY);
                    }
                    let col_names: Vec<&str> =
                        points.columns.iter().map(|c| c.name.as_str()).collect();
                    for (row_index, row) in points.rows.iter().enumerate() {
                        if !points.columns.is_empty() && row.values.len() != points.columns.len() {
                            let place = row.place.as_option().unwrap_or(&*condition.place);
                            self.error(
                                place,
                                names::points_row_len(
                                    &points.name.name,
                                    row_index + 1,
                                    row.values.len(),
                                    &col_names,
                                ),
                            );
                        }
                        for value in &row.values {
                            if expression::tree(value, false).is_ok()
                                && let Err((_, why)) = expression::written_quantity(value)
                            {
                                self.error(&value.place, why);
                            }
                        }
                    }
                }
                Some(_) => {}
            }
        }
    }

    /// That `arguments`, an instance's parameters of its type, are each
    /// given once, as an identifier, and each of a value that a file could
    /// write.
    fn arguments(&mut self, arguments: &[Argument]) {
        self.keywords(arguments.iter().map(|a| (a.name.as_str(), &*a.place)));
        for argument in arguments {
            match &argument.value {
                None => {
                    self.error(&argument.place, format!("{} has no value", argument.name));
                }
                // A file writes a list of none as [], which reads as a list
                // of names, so that a model of no expressions wouldn't print
                // as itself.
                Some(argument::Value::Expressions(expressions))
                    if expressions.values.is_empty() =>
                {
                    self.error(
                        &expressions.place,
                        format!(
                            "{} is a list of no expressions, which a file writes as [], a list of no names: hold an empty list as References of no names",
                            argument.name
                        ),
                    );
                }
                Some(argument::Value::SourcesFor(sf)) => {
                    if sf.group.as_option().is_none() {
                        self.error(
                            &sf.place,
                            format!(
                                "{}'s sources_for(...) needs a port group name",
                                argument.name
                            ),
                        );
                    }
                    if sf.terminal.as_option().is_none() {
                        self.error(
                            &sf.place,
                            format!(
                                "{}'s sources_for(...) needs terminal = \"p\" or \"n\"",
                                argument.name
                            ),
                        );
                    }
                }
                Some(_) => {}
            }
        }
    }

    /// That `over`, an instance's condition of its own where it states one,
    /// sets something, each figure finite.
    fn over_condition(&mut self, over: Option<&ConditionOverride>) {
        let Some(over) = over else {
            return;
        };
        if over.corner.is_unset() && over.temperature.is_none() && over.supply.is_none() {
            self.error(&over.place, names::PVT_EMPTY);
        }
        if let Some(temperature) = over.temperature {
            self.number(&over.place, temperature, names::TEMPERATURE);
        }
        if let Some(supply) = over.supply {
            self.number(&over.place, supply, names::SUPPLY);
        }
    }

    fn reason(&mut self, reason: Option<&Reason>, what: &str) {
        if let Some(reason) = reason
            && reason.why.trim().is_empty()
        {
            self.error(&reason.place, format!("{what} says why: it is empty"));
        }
    }

    fn required_reason(&mut self, place: &Place, reason: Option<&Reason>, what: &str) {
        match reason {
            None => self.error(place, format!("{what} says why: it is empty")),
            Some(reason) => self.reason(Some(reason), what),
        }
    }

    fn pdk_list(&mut self, pdks: &[Reference]) {
        let mut seen: Vec<&str> = Vec::new();
        for pdk in pdks {
            if pdk.name.is_empty() || pdk.name.chars().any(char::is_control) {
                self.error(
                    &pdk.place,
                    format!(
                        "{} is no PDK name: write a non-empty name without control characters",
                        print::quote(&pdk.name)
                    ),
                );
            } else if seen.contains(&pdk.name.as_str()) {
                self.error(&pdk.place, names::twice("pdks", &pdk.name));
            }
            seen.push(pdk.name.as_str());
        }
    }
}

/// Every fault of `bench`'s structure.
pub fn bench(bench: &Bench) -> Vec<Diagnostic> {
    let mut structure = Structure {
        file: File::Bench,
        diagnostics: Vec::new(),
    };
    // A bench holds no expectation, so no bound of each key's own.
    let mut copy = bench.clone();
    let mut marked = 0;
    crate::walk::bench(&mut copy, &mut |found| marked += usize::from(found.each));
    if marked > 0 {
        structure.error(&Place::default(), names::EACH_LIMIT_ALONE);
    }
    structure.formulas(&bench.formulas, false);
    structure.keys(
        "fixtures",
        Some(Key::Name),
        false,
        bench.fixtures.iter().map(|f| (f.name.as_str(), &*f.place)),
    );
    // A bench binds its formulas and its fixtures at its top, each name once.
    for fixture in &bench.fixtures {
        if bench
            .formulas
            .iter()
            .any(|bound| bound.name == fixture.name)
        {
            structure.error(
                &fixture.place,
                format!("{} is bound twice: a name is bound once", fixture.name),
            );
        }
    }
    for fixture in &bench.fixtures {
        structure.doc(&fixture.place, &fixture.doc);
        if fixture.elements.is_empty() && fixture.wires.is_empty() && fixture.labels.is_empty() {
            structure.error(
                &fixture.place,
                format!("fixture {} needs elements with at = (x, y)", fixture.name),
            );
        }
        structure.keys(
            "a fixture's parameters",
            Some(Key::Name),
            false,
            fixture
                .parameters
                .iter()
                .map(|p| (p.name.as_str(), &*p.place)),
        );
        for parameter in &fixture.parameters {
            if let Some(why) = names::dimension_refusal(&parameter.dimension) {
                structure.error(&parameter.place, why);
            }
            structure.unshadowed(
                &bench.formulas,
                &parameter.name,
                &parameter.place,
                &format!("a parameter of fixture {}", fixture.name),
            );
        }
        structure.keys(
            "elements",
            Some(Key::Element),
            true,
            fixture
                .elements
                .iter()
                .map(|e| (e.name.as_str(), &*e.place)),
        );
        for element in &fixture.elements {
            structure.doc(&element.place, &element.doc);
            if element.kind.is_none() {
                structure.error(
                    &element.place,
                    format!("element {} has no kind", element.name),
                );
            }
            match element.at.as_option() {
                None => structure.error(
                    &element.place,
                    format!(
                        "element {} needs at = (x, y) in fixture {}",
                        element.name, fixture.name
                    ),
                ),
                Some(at) if at.x < 0 || at.y < 0 => structure.error(
                    &at.place,
                    format!(
                        "element {}'s at ({}, {}) has a negative coordinate: grid coordinates are non-negative",
                        element.name, at.x, at.y
                    ),
                ),
                Some(_) => {}
            }
            if !matches!(element.turn, 0 | 90 | 180 | 270) {
                structure.error(
                    &element.place,
                    format!(
                        "element {}'s turn is {}: expected 0, 90, 180 or 270",
                        element.name, element.turn
                    ),
                );
            }
        }
        for wire in &fixture.wires {
            structure.doc(&wire.place, &wire.doc);
            for step in &wire.steps {
                match &step.kind {
                    Some(wire_step::Kind::Connection(connection)) => {
                        if crate::references::connection_of(connection).is_none() {
                            structure.error(
                                &connection.place,
                                "a connection of an element is of no kind",
                            );
                        }
                        if connection.part.is_empty()
                            || connection.part.contains('.')
                            || connection.name.is_empty()
                        {
                            structure.error(
                                &connection.place,
                                format!(
                                    "wire step reference \"{}.{}\" needs non-empty element (without `.`) and connection names",
                                    connection.part, connection.name
                                ),
                            );
                        }
                    }
                    Some(wire_step::Kind::Point(point)) => {
                        if point.x < 0 || point.y < 0 {
                            structure.error(
                                &point.place,
                                format!(
                                    "wire step point ({}, {}) has a negative coordinate: grid coordinates are non-negative",
                                    point.x, point.y
                                ),
                            );
                        }
                    }
                    Some(wire_step::Kind::TrackX(v)) if *v < 0 => {
                        structure.error(
                            &step.place,
                            format!(
                                "track x({v}) has a negative coordinate: grid coordinates are non-negative"
                            ),
                        );
                    }
                    Some(wire_step::Kind::TrackY(v)) if *v < 0 => {
                        structure.error(
                            &step.place,
                            format!(
                                "track y({v}) has a negative coordinate: grid coordinates are non-negative"
                            ),
                        );
                    }
                    Some(wire_step::Kind::TrackX(_) | wire_step::Kind::TrackY(_)) => {}
                    None => structure.error(&step.place, "a wire step has no kind"),
                }
            }
        }
        for label in &fixture.labels {
            structure.doc(&label.place, &label.doc);
            match &label.at {
                Some(label::At::Connection(connection)) => {
                    if crate::references::connection_of(connection).is_none() {
                        structure.error(
                            &connection.place,
                            "a connection of an element is of no kind",
                        );
                    }
                    if connection.part.is_empty()
                        || connection.part.contains('.')
                        || connection.name.is_empty()
                    {
                        structure.error(
                            &connection.place,
                            format!(
                                "label reference \"{}.{}\" needs non-empty element (without `.`) and connection names",
                                connection.part, connection.name
                            ),
                        );
                    }
                }
                Some(label::At::Point(point)) => {
                    if point.x < 0 || point.y < 0 {
                        structure.error(
                            &point.place,
                            format!(
                                "label point ({}, {}) has a negative coordinate: grid coordinates are non-negative",
                                point.x, point.y
                            ),
                        );
                    }
                }
                None => structure.error(&label.place, "a label has no at"),
            }
            if label.side.as_known().is_none() {
                structure.error(
                    &label.side_place,
                    "label's side is not a valid direction: expected top, bottom, left or right",
                );
            }
        }
    }
    structure.keys(
        "measurements",
        Some(Key::Name),
        true,
        bench
            .measurements
            .iter()
            .map(|m| (m.name.as_str(), &*m.place)),
    );
    // A bench's fixtures and measurements are one namespace, as a spec reads
    // both by name, `bench().follower` and `bench().offset`.
    for instance in &bench.measurements {
        if bench
            .fixtures
            .iter()
            .any(|fixture| fixture.name == instance.name)
        {
            structure.error(
                &instance.place,
                format!(
                    "{} is a fixture and a measurement: name them apart, as a spec reads both as bench().{}",
                    instance.name, instance.name
                ),
            );
        }
    }
    for instance in &bench.measurements {
        structure.doc(&instance.place, &instance.doc);
        structure.identifier(&instance.r#type.place, &instance.r#type.name);
        structure.arguments(&instance.arguments);
        structure.fixture_use(&instance.fixture);
        structure.over_condition(instance.at.as_option());
    }
    structure.canonical(print::faults_bench(bench));
    structure.diagnostics
}

/// Every fault of `spec`'s structure.
pub fn spec(spec: &Spec) -> Vec<Diagnostic> {
    let mut structure = Structure {
        file: File::Spec,
        diagnostics: Vec::new(),
    };
    // Of every expression marked a bound of each key's own, those of
    // expectations' limits alone, which `each` holds to an each(...)
    // expectation's.
    let mut copy = spec.clone();
    let mut marked = 0;
    crate::walk::spec(&mut copy, &mut |found| marked += usize::from(found.each));
    let bounded: usize = spec
        .tests
        .iter()
        .flat_map(|test| &test.expectations)
        .map(|expectation| {
            bounds(expectation)
                .iter()
                .filter(|bound| bound.each)
                .count()
        })
        .sum();
    if marked > bounded {
        structure.error(&Place::default(), names::EACH_LIMIT_ALONE);
    }
    structure.formulas(&spec.formulas, true);
    structure.keys(
        "dc_states",
        Some(Key::Name),
        true,
        spec.dc_states.iter().map(|s| (s.name.as_str(), &*s.place)),
    );
    structure.keys(
        "activities",
        Some(Key::Name),
        true,
        spec.activities.iter().map(|a| (a.name.as_str(), &*a.place)),
    );
    // A spec's hooks are one namespace, as a Python class's methods are, of
    // which its class is made (ledare/spec/data_spec.py).
    for activity in &spec.activities {
        if spec
            .dc_states
            .iter()
            .any(|state| state.name == activity.name)
        {
            structure.error(
                &activity.place,
                format!(
                    "{} is a DC state and an activity: name them apart",
                    activity.name
                ),
            );
        }
    }
    for state in &spec.dc_states {
        structure.doc(&state.place, &state.doc);
        structure.fixture_use(&state.fixture);
    }
    for activity in &spec.activities {
        structure.doc(&activity.place, &activity.doc);
        structure.fixture_use(&activity.fixture);
    }
    structure.reason(spec.no_dc_state.as_option(), "no_dc_state");
    structure.reason(spec.no_activity.as_option(), "no_activity");
    structure.reason(spec.no_steering.as_option(), "no_steering");
    structure.keys(
        "tests",
        Some(Key::Name),
        true,
        spec.tests.iter().map(|t| (t.name.as_str(), &*t.place)),
    );
    for test in &spec.tests {
        structure.doc(&test.place, &test.doc);
        if let Some(why) = names::test_refusal(&test.name) {
            structure.error(&test.place, why);
        }
        structure.sum(&test.place, &test.conditions, &test.added);
        structure.keys(
            "measures",
            Some(Key::Name),
            false,
            test.measures.iter().map(|m| (m.name.as_str(), &*m.place)),
        );
        for measure in &test.measures {
            structure.unshadowed(
                &spec.formulas,
                &measure.name,
                &measure.place,
                &format!("a measure of test {}", test.name),
            );
            structure.identifier(&measure.instance.place, &measure.instance.name);
            if let Some(measure::Population::MonteCarlo(samples)) = &measure.population {
                if samples.samples < LEAST_SAMPLES {
                    structure.error(
                        &samples.place,
                        format!(
                            "samples is a whole number of samples, at least {LEAST_SAMPLES}, as 50"
                        ),
                    );
                }
                // A look's words, which a spec's reader refuses too.
                let masked = match &samples.mask {
                    Some(monte_carlo::Mask::Only(found)) => Some(("only", &found.place)),
                    Some(monte_carlo::Mask::Without(found)) => Some(("without", &found.place)),
                    None => None,
                };
                if let Some((word, place)) = masked {
                    structure.error(place, names::masked_in_a_spec(word));
                }
            }
        }
        structure.keys(
            "derived",
            Some(Key::Name),
            false,
            test.derived.iter().map(|d| (d.name.as_str(), &*d.place)),
        );
        for derived in &test.derived {
            structure.unshadowed(
                &spec.formulas,
                &derived.name,
                &derived.place,
                &format!("a derived value of test {}", test.name),
            );
            if test
                .measures
                .iter()
                .any(|measure| measure.name == derived.name)
            {
                structure.error(
                    &derived.place,
                    format!(
                        "{} is a measure and a derived value of test {}: name them apart",
                        derived.name, test.name
                    ),
                );
            }
            if derived.value.as_option().is_none() {
                structure.error(
                    &derived.place,
                    format!(
                        "derived value {} of test {} has no value",
                        derived.name, test.name
                    ),
                );
            }
            let reductions: Vec<&str> = [
                (derived.sum, "sum"),
                (derived.greatest, "greatest"),
                (derived.least, "least"),
                (derived.peak_to_peak, "peak_to_peak"),
                (derived.greatest_to_least_ratio, "greatest_to_least_ratio"),
            ]
            .into_iter()
            .filter_map(|(set, name)| set.then_some(name))
            .collect();
            if reductions.len() > 1 {
                structure.error(
                    &derived.place,
                    format!(
                        "derived value {} takes at most one collection reduction, not {}: keep one",
                        derived.name,
                        crate::diagnostic::listed(&reductions)
                    ),
                );
            }
            structure.over(
                &derived.place,
                derived.greatest
                    || derived.least
                    || derived.peak_to_peak
                    || derived.greatest_to_least_ratio,
                derived.over.as_option(),
                derived.per.as_option(),
            );
        }
        if let Some(after) = test.after_layout.as_option() {
            if !after.conditions.is_empty() || !after.added.is_empty() {
                structure.sum(&after.place, &after.conditions, &after.added);
            }
            if after.samples > 0 && after.samples < LEAST_SAMPLES {
                structure.error(
                    &after.samples_place,
                    format!(
                        "samples is a whole number of samples, at least {LEAST_SAMPLES}, as 20"
                    ),
                );
            }
            if after.conditions.is_empty() && after.samples == 0 {
                structure.error(
                    &after.place,
                    "after_layout must set at least one of conditions or samples",
                );
            }
            structure.pdk_list(&after.pdks);
            structure.required_reason(&after.place, after.why.as_option(), "after_layout's why");
        }
        if let Some(marked) = test.run_only.as_option()
            && (!marked.conditions.is_empty() || !marked.added.is_empty())
        {
            structure.sum(&marked.place, &marked.conditions, &marked.added);
        }
        if test.expectations.is_empty() {
            structure.error(&test.place, "a test expects something: expect is empty");
        }
        for expectation in &test.expectations {
            structure.doc(&expectation.place, &expectation.doc);
            // Its forms, and its label: of a value of one form, its `{}`
            // too, which a model of two forms says nothing of.
            let before = structure.diagnostics.len();
            structure.each(expectation);
            let measured =
                (structure.diagnostics.len() == before).then(|| names::Measured::of(expectation));
            if expectation.label.trim().is_empty() {
                structure.error(
                    &expectation.place,
                    "a label names the expectation in its report: it is empty",
                );
            } else if let Some(why) = names::label_refusal(&expectation.label, measured) {
                structure.error(&expectation.place, why);
            }
            structure.over(
                &expectation.place,
                expectation.greatest
                    || expectation.least
                    || expectation.peak_to_peak
                    || expectation.greatest_to_least_ratio,
                expectation.over.as_option(),
                expectation.per.as_option(),
            );
            // A band states its kind, as its file's keyword does.
            if let Some(expectation::Limit::Within(tolerance)) = &expectation.limit
                && crate::band(tolerance).is_none()
            {
                structure.error(&expectation.place, names::WITHIN_TAKES);
            }
        }
    }
    structure.canonical(print::faults_spec(spec));
    structure.diagnostics
}

/// The bounds of `expectation`'s limit, in their order.
fn bounds(expectation: &Expectation) -> Vec<&Expression> {
    match &expectation.limit {
        Some(expectation::Limit::AtLeast(bound) | expectation::Limit::AtMost(bound)) => {
            vec![bound.as_ref()]
        }
        Some(expectation::Limit::Between(range)) => {
            vec![range.low.as_option(), range.high.as_option()]
                .into_iter()
                .flatten()
                .collect()
        }
        Some(expectation::Limit::Within(tolerance)) => tolerance
            .target
            .as_option()
            .into_iter()
            .chain(crate::band(tolerance).map(|(_, by)| by))
            .collect(),
        Some(expectation::Limit::IsTrue(_)) | None => Vec::new(),
    }
}
