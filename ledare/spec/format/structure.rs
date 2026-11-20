//! A model's structure, which the checker holds every model to before it
//! checks its meaning: a GUI edits the proto without a file, so the checker
//! trusts no reader. Each name is of its kind and once among its siblings,
//! a bench's fixtures and measurements of one namespace, a file's formulas
//! bound once at its top, beside a bench's fixtures, and each bare name of
//! one thing in its file, so that no fixture's parameter or test's measure
//! is named as a formula; a bench's formulas are values, and each of a
//! spec's of the kind that its file reads it as; each oneof is set,
//! and each count, reason, doc, drawing and name that the printer writes
//! bare, and the model's canonical text's length, is one that a file could
//! write, in the reader's words (names.rs), so that a model and a file are
//! refused alike.

use quantity::evaluator::{Binary, Node};

use crate::diagnostic::{At, Diagnostic, File};
use crate::expression;
use crate::model::{
    Axis, Bench, Expectation, FixtureUse, Formula, Place, Reason, Spec, argument, axis, formula,
    measure,
};
use crate::names::{self, Key, LEAST_SAMPLES};
use crate::print;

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
    /// has one, and each once.
    fn keys<'m>(
        &mut self,
        what: &str,
        key: Option<Key>,
        items: impl IntoIterator<Item = (&'m str, &'m Place)>,
    ) {
        let mut seen: Vec<&str> = Vec::new();
        for (name, place) in items {
            if let Some(key) = key
                && let Some(why) = names::refusal(name, what, key)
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
    /// the reader's words.
    fn each(&mut self, expectation: &Expectation) {
        let place = &expectation.place;
        let valued = expectation.value.as_option().is_some();
        if expectation.each && expectation.every {
            self.error(
                place,
                "an expectation's value is each(...)'s figures or every(...)'s, not both: unset each or every",
            );
        }
        if expectation.every && !expectation.entries.is_empty() {
            self.error(
                place,
                "every(...) reads a path across a collection, its value, and no entries: unset the entries",
            );
        }
        match (expectation.each, expectation.entries.is_empty(), valued) {
            (false, false, _) if !expectation.every => self.error(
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
    /// conditions; each of the kind that its file reads it as: conditions
    /// where it calls an axis or names a formula of conditions above it, a
    /// value elsewhere (read.rs, `is_conditions`).
    fn formulas(&mut self, formulas: &[Formula], conditions: bool) {
        self.keys(
            "formulas",
            Some(Key::Name),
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
                    // A value whose product names a formula of conditions
                    // above it reads as conditions.
                    let Ok(converted) = expression::tree(expression, false) else {
                        continue;
                    };
                    let mut factors = vec![&converted.tree];
                    while let Some(factor) = factors.pop() {
                        match &factor.node {
                            Node::Binary(Binary::Multiply, left, right) => {
                                factors.push(left);
                                factors.push(right);
                            }
                            Node::Name(path)
                                if path.len() == 1 && of_conditions(above, &path[0]) =>
                            {
                                self.error(
                                    &bound.place,
                                    format!(
                                        "{} names {}, a formula of conditions above it, as a factor, so its file reads it as a product of conditions: bind it as one",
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
                Some(formula::Value::Conditions(_)) if !conditions => self.error(
                    &bound.place,
                    format!(
                        "{} binds conditions, which a bench has none of: a spec's tests read conditions",
                        bound.name
                    ),
                ),
                Some(formula::Value::Conditions(product)) => {
                    self.axes(&product.axes);
                    let read = product.axes.iter().any(|found| match &found.kind {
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
                Some(_) => {}
            }
        }
    }

    fn reason(&mut self, reason: Option<&Reason>, what: &str) {
        if let Some(reason) = reason
            && reason.why.trim().is_empty()
        {
            self.error(&reason.place, format!("{what} says why: it is empty"));
        }
    }
}

/// Every fault of `bench`'s structure.
pub fn bench(bench: &Bench) -> Vec<Diagnostic> {
    let mut structure = Structure {
        file: File::Bench,
        diagnostics: Vec::new(),
    };
    structure.formulas(&bench.formulas, false);
    structure.keys(
        "fixtures",
        Some(Key::Name),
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
        // A file holds a drawing as it is, in a raw triple-quoted string,
        // which the printer writes it in.
        let drawing = &fixture.drawing;
        if !file_drawing::quotable(&drawing.text) {
            structure.error(&drawing.place, file_drawing::UNQUOTABLE);
        }
        structure.keys(
            "a fixture's parameters",
            Some(Key::Name),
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
        }
    }
    structure.keys(
        "measurements",
        Some(Key::Name),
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
        structure.keywords(
            instance
                .arguments
                .iter()
                .map(|a| (a.name.as_str(), &*a.place)),
        );
        for argument in &instance.arguments {
            match &argument.value {
                None => {
                    structure.error(&argument.place, format!("{} has no value", argument.name));
                }
                // A file writes a list of none as [], which reads as a list
                // of names, so that a model of no expressions wouldn't print
                // as itself.
                Some(argument::Value::Expressions(expressions))
                    if expressions.values.is_empty() =>
                {
                    structure.error(
                        &expressions.place,
                        format!(
                            "{} is a list of no expressions, which a file writes as [], a list of no names: hold an empty list as References of no names",
                            argument.name
                        ),
                    );
                }
                Some(_) => {}
            }
        }
        structure.fixture_use(&instance.fixture);
        if let Some(over) = instance.at.as_option() {
            if over.corner.is_unset() && over.temperature.is_none() && over.supply.is_none() {
                structure.error(&over.place, names::PVT_EMPTY);
            }
            if let Some(temperature) = over.temperature {
                structure.number(&over.place, temperature, names::TEMPERATURE);
            }
            if let Some(supply) = over.supply {
                structure.number(&over.place, supply, names::SUPPLY);
            }
        }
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
    structure.formulas(&spec.formulas, true);
    structure.keys(
        "dc_states",
        Some(Key::Name),
        spec.dc_states.iter().map(|s| (s.name.as_str(), &*s.place)),
    );
    structure.keys(
        "activities",
        Some(Key::Name),
        spec.activities.iter().map(|a| (a.name.as_str(), &*a.place)),
    );
    // A spec's hooks are one namespace, as a Python spec's methods are, of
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
        spec.tests.iter().map(|t| (t.name.as_str(), &*t.place)),
    );
    for test in &spec.tests {
        structure.doc(&test.place, &test.doc);
        if let Some(why) = names::test_refusal(&test.name) {
            structure.error(&test.place, why);
        }
        structure.axes(&test.conditions);
        structure.keys(
            "measures",
            Some(Key::Name),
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
            if let Some(measure::Population::MonteCarlo(samples)) = &measure.population
                && samples.samples < LEAST_SAMPLES
            {
                structure.error(
                    &samples.place,
                    format!(
                        "samples is a whole number of samples, at least {LEAST_SAMPLES}, as 50"
                    ),
                );
            }
        }
        if test.expectations.is_empty() {
            structure.error(&test.place, "a test expects something: expect is empty");
        }
        for expectation in &test.expectations {
            structure.doc(&expectation.place, &expectation.doc);
            if expectation.label.trim().is_empty() {
                structure.error(
                    &expectation.place,
                    "a label names the expectation in its report: it is empty",
                );
            }
            structure.each(expectation);
        }
    }
    structure.canonical(print::faults_spec(spec));
    structure.diagnostics
}
