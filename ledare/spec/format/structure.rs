//! A model's structure, which the checker holds every model to before it
//! checks its meaning: a GUI edits the proto without a file, so the checker
//! trusts no reader. Each name is of its kind and once among its siblings,
//! a bench's fixtures and measurements of one namespace, each oneof is set,
//! and each count, reason, doc, drawing and name that the printer writes
//! bare, and the model's canonical text's length, is one that a file could
//! write, in the reader's words (names.rs), so that a model and a file are
//! refused alike.

use crate::diagnostic::{At, Diagnostic, File};
use crate::model::{Bench, FixtureUse, Place, Reason, Spec, axis, measure};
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
    structure.keys(
        "fixtures",
        Some(Key::Name),
        bench.fixtures.iter().map(|f| (f.name.as_str(), &*f.place)),
    );
    for fixture in &bench.fixtures {
        structure.doc(&fixture.place, &fixture.doc);
        // A file holds a drawing as it is, in a raw triple-quoted string,
        // which the printer writes it in.
        let drawing = &fixture.drawing;
        if !print::holds(&drawing.text, '"') && !print::holds(&drawing.text, '\'') {
            structure.error(&drawing.place, names::UNQUOTABLE);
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
            if argument.value.is_none() {
                structure.error(&argument.place, format!("{} has no value", argument.name));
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
        for condition in &test.conditions {
            match &condition.kind {
                None => structure.error(&condition.place, "an axis of conditions has no kind"),
                Some(axis::Kind::Temperatures(numbers)) | Some(axis::Kind::Supplies(numbers))
                    if numbers.values.is_empty() =>
                {
                    structure.error(
                        &condition.place,
                        "an axis of numbers takes one value or more",
                    );
                }
                Some(axis::Kind::Temperatures(numbers)) => {
                    for value in &numbers.values {
                        structure.number(&condition.place, *value, names::TEMPERATURE);
                    }
                }
                Some(axis::Kind::Supplies(numbers)) => {
                    for value in &numbers.values {
                        structure.number(&condition.place, *value, names::SUPPLY);
                    }
                }
                Some(_) => {}
            }
        }
        structure.keys(
            "measures",
            Some(Key::Name),
            test.measures.iter().map(|m| (m.name.as_str(), &*m.place)),
        );
        for measure in &test.measures {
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
        }
    }
    structure.canonical(print::faults_spec(spec));
    structure.diagnostics
}
