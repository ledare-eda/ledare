// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's structure (proposals/done/looks.md, step 3), which the checker holds
//! a look's model to before it checks its meaning, as it holds a bench's and
//! a spec's (structure.rs, of which this module is a child): each query of
//! one source, with the keywords that its source takes; each name of its
//! kind and once; and each part one that a file could write, so that a
//! model and a file are refused alike.

use reference_kinds::Wanted;

use super::Structure;
use crate::columns::{AXES, bare, read_as};
use crate::diagnostic::{Diagnostic, File};
use crate::model::{
    Argument, Conditions, Look, NetGroup, Place, Query, monte_carlo, query, simulated,
};
use crate::names::{self, Key, LEAST_SAMPLES};
use crate::print;
use crate::read::{
    GROUPED, MASKED, ONE_POPULATION, UNLABELLED, WITHOUT_NONE, group_list, mask_listed_refusal,
    named_refusal, simulated_name,
};
use crate::references::{held_to, written};

/// The words of a query's `simulate`, which a measure written whole names no
/// type by, as a file reads each as itself.
const SIMULATE_WORDS: &[&str] = &[
    "altered",
    "bench",
    "gradients",
    "monte_carlo",
    "wiring_ablation",
];

/// Whether a measure of `asked` is a population of cases of its wiring.
pub(crate) fn ablates(asked: &Query) -> bool {
    matches!(&asked.source, Some(query::Source::Simulate(planned))
        if planned.measures.iter().any(|measure| measure.wiring_ablation.is_set()))
}

/// Every fault of `look`'s structure.
pub fn look(look: &Look) -> Vec<Diagnostic> {
    let mut structure = Structure {
        file: File::Look,
        diagnostics: Vec::new(),
    };
    structure.formulas(&look.formulas, true);
    if look.queries.is_empty() {
        structure.error(
            &Place::default(),
            "a look has one query or more, as queries = {\"slow\": query(test = \"decisions\", ...)}",
        );
    }
    structure.keys(
        "queries",
        Some(Key::Name),
        true,
        look.queries.iter().map(|q| (q.name.as_str(), &*q.place)),
    );
    let formulas: Vec<&str> = look.formulas.iter().map(|f| f.name.as_str()).collect();
    for asked in &look.queries {
        structure.query(asked, &formulas);
    }
    structure.canonical(print::faults_look(look));
    structure.diagnostics
}

impl Structure {
    /// `asked`'s structure, of a look whose formulas are named `formulas`.
    fn query(&mut self, asked: &Query, formulas: &[&str]) {
        let place = &asked.place;
        let name = &asked.name;
        self.doc(place, &asked.doc);
        let source = match &asked.source {
            Some(query::Source::Test(_)) => "test",
            Some(query::Source::Activity(_)) => "activity",
            Some(query::Source::Simulate(_)) => "simulate",
            None => {
                self.error(
                    place,
                    format!(
                        "query {name} states its source, one of test = \"...\", activity = \"...\" or simulate = [...]"
                    ),
                );
                ""
            }
        };
        if asked.r#where.is_set() && source == "simulate" {
            self.error(
                place,
                format!("query {name} simulates, and where chooses among the calls of a test or an activity: plan its calls at conditions"),
            );
        }
        if asked.conditions.is_set() && matches!(source, "test" | "activity") {
            self.error(
                place,
                format!("query {name} reads a {source}, and conditions plan the calls of a query that simulates: choose among its calls with where"),
            );
        }
        if asked.measure.is_set() && source != "test" {
            self.error(
                place,
                format!("query {name} isn't of a test, whose measures measure keeps one of"),
            );
        }
        if asked.seeds.is_set() && source == "activity" {
            self.error(
                place,
                format!("query {name} reads an activity, whose calls are of no Monte Carlo population, whose samples seeds keep"),
            );
        }
        if !asked.named.is_empty() && source == "activity" {
            self.error(
                place,
                format!("query {name} reads an activity, whose simulations have no names that named keeps"),
            );
        }
        for (keyword, found) in [
            ("where", asked.r#where.as_option()),
            ("conditions", asked.conditions.as_option()),
        ] {
            if let Some(found) = found {
                self.conditions(place, keyword, found);
            }
        }
        let mut columns: Vec<String> = Vec::new();
        for column in &asked.columns {
            let Some(value) = column.value.as_option() else {
                self.error(place, format!("a column of query {name} has no value"));
                continue;
            };
            let at = value.place.as_option().unwrap_or(place);
            if !column.name.is_empty() {
                let label_at = column.place.as_option().unwrap_or(at);
                self.identifier(label_at, &column.name);
                if formulas.contains(&column.name.as_str()) {
                    self.error(
                        label_at,
                        format!(
                            "{} is a formula's name, and a label names a column that a later one reads by it: label it otherwise",
                            column.name
                        ),
                    );
                }
                if AXES.contains(&column.name.as_str()) {
                    self.error(
                        label_at,
                        format!(
                            "{} names a plot's axis, which its table holds beside its columns, as time, frequency and sweep: label it otherwise",
                            column.name
                        ),
                    );
                }
            } else if bare(value).is_none() {
                self.error(at, UNLABELLED);
            }
            // Named by its label or by its vector, once among its query's
            // columns.
            if let Some(named) = read_as(column) {
                if columns.contains(&named) {
                    self.error(at, names::twice("columns", &named));
                }
                columns.push(named);
            }
        }
        if let Some(window) = asked.window.as_option()
            && (window.start.is_unset() || window.stop.is_unset())
        {
            self.error(
                &window.place,
                "a window states its start and its stop, as window = (period, 2 * period)",
            );
        }
        if let Some(seeds) = asked.seeds.as_option() {
            if ablates(asked) {
                self.error(
                    &seeds.place,
                    format!("query {name} plans a wiring ablation, whose cases are no Monte Carlo samples, which seeds keeps: ablate the wiring in a query of its own"),
                );
            }
            if seeds.values.is_empty() {
                self.error(
                    &seeds.place,
                    "seeds keeps one sample or more, as seeds = [17]: unset it to keep every one",
                );
            }
            let mut seen: Vec<u32> = Vec::new();
            for seed in &seeds.values {
                if *seed == 0 {
                    self.error(
                        &seeds.place,
                        "a seed is a sample's number, a whole number from 1, as 17",
                    );
                } else if seen.contains(seed) {
                    self.error(&seeds.place, names::twice("seeds", &seed.to_string()));
                }
                seen.push(*seed);
            }
        }
        let mut seen: Vec<&str> = Vec::new();
        for found in &asked.named {
            if let Some(why) = named_refusal(&found.name) {
                self.error(&found.place, why);
            } else if seen.contains(&found.name.as_str()) {
                self.error(&found.place, names::twice("named", &found.name));
            }
            seen.push(&found.name);
        }
        if let Some(query::Source::Simulate(planned)) = &asked.source {
            if planned.measures.is_empty() {
                self.error(
                    &planned.place,
                    "simulate lists one measure or more, as [bench().decisions]",
                );
            }
            let mut known: Vec<&str> = Vec::new();
            for measure in &planned.measures {
                let at = &measure.place;
                if !measure.name.is_empty()
                    && let Some(why) = names::refusal(&measure.name, "measures", Key::Name, false)
                {
                    self.error(at, why);
                }
                let labelled = !measure.name.is_empty();
                match &measure.measure {
                    None => self.error(at, "a measure of simulate has no instance"),
                    Some(simulated::Measure::Instance(found)) => {
                        self.identifier(&found.place, &found.name);
                    }
                    Some(simulated::Measure::Altered(found)) => {
                        if !labelled {
                            self.error(
                                at,
                                "altered(...) is labelled with the name that its calls are known by, as top := altered(...)",
                            );
                        }
                        self.identifier(&found.instance.place, &found.instance.name);
                        self.arguments(&found.arguments);
                        self.keywords_of_the_format(&found.arguments);
                        self.keywords(
                            found
                                .fixture
                                .iter()
                                .map(|binding| (binding.name.as_str(), &*binding.place)),
                        );
                        for binding in &found.fixture {
                            if binding.value.is_unset() {
                                self.error(
                                    &binding.place,
                                    format!("{} has no value", binding.name),
                                );
                            }
                        }
                        self.over_condition(found.at.as_option());
                        if found.arguments.is_empty()
                            && found.fixture.is_empty()
                            && found.at.is_unset()
                        {
                            self.error(
                                &found.place,
                                "altered(...) replaces one parameter or more: measure the bench's instance alone as the bench does",
                            );
                        }
                    }
                    Some(simulated::Measure::Written(found)) => {
                        if !labelled {
                            self.error(
                                at,
                                "an instance written whole is labelled with the name that its calls are known by, as own := amplifier_offset(...)",
                            );
                        }
                        if !found.name.is_empty() {
                            self.error(
                                at,
                                "an instance written whole in simulate is named by its label: unset its name",
                            );
                        }
                        self.doc(&found.place, &found.doc);
                        self.identifier(&found.r#type.place, &found.r#type.name);
                        if SIMULATE_WORDS.contains(&found.r#type.name.as_str()) {
                            self.error(
                                &found.r#type.place,
                                format!(
                                    "{} is a word of simulate's, which names no type",
                                    found.r#type.name
                                ),
                            );
                        }
                        self.arguments(&found.arguments);
                        self.keywords_of_the_format(&found.arguments);
                        self.fixture_use(&found.fixture);
                        self.over_condition(found.at.as_option());
                    }
                }
                if let Some(samples) = measure.monte_carlo.as_option() {
                    if samples.samples < LEAST_SAMPLES {
                        self.error(
                            &samples.place,
                            format!(
                                "samples is a whole number of samples, at least {LEAST_SAMPLES}, as 30"
                            ),
                        );
                    }
                    self.mask(samples.mask.as_ref());
                    if let Some(ablation) = measure.wiring_ablation.as_option() {
                        self.error(&ablation.place, ONE_POPULATION);
                    }
                }
                if let Some(ablation) = measure.wiring_ablation.as_option() {
                    self.together(&ablation.together);
                }
                let known_as = simulated_name(measure);
                if !known_as.is_empty() {
                    if known.contains(&known_as) {
                        self.error(at, names::twice("simulate", known_as));
                    }
                    known.push(known_as);
                }
            }
        }
    }

    /// That `mask`, a Monte Carlo population's `only` or `without`, is as
    /// the reader reads one: each a part, each once and none under another, and no `without = []`.
    fn mask(&mut self, mask: Option<&monte_carlo::Mask>) {
        let (word, found) = match mask {
            Some(monte_carlo::Mask::Only(found)) => ("only", found),
            Some(monte_carlo::Mask::Without(found)) => ("without", found),
            None => return,
        };
        if word == "without" && found.names.is_empty() {
            self.error(&found.place, WITHOUT_NONE);
        }
        let mut listed: Vec<&str> = Vec::new();
        let what = format!("each of {word}");
        let wanted = Wanted {
            what: &what,
            ..MASKED
        };
        for path in &found.names {
            match (held_to(&wanted, path).err())
                .or_else(|| mask_listed_refusal(word, &path.name, &listed))
            {
                Some(why) => self.error(&path.place, why),
                None => listed.push(&path.name),
            }
        }
    }

    /// That `groups`, a wiring ablation's, are as the reader reads them: each
    /// named once, of one or more of what a group lists, each once.
    fn together(&mut self, groups: &[NetGroup]) {
        let named = groups.iter().map(|group| (&*group.name, &*group.place));
        self.keys("together", Some(Key::Group), true, named);
        for group in groups {
            if group.nets.is_empty() {
                self.error(&group.place, group_list(&group.name));
            }
            let what = format!("each of {}", group.name);
            let wanted = Wanted {
                what: &what,
                ..GROUPED
            };
            let mut seen: Vec<String> = Vec::new();
            for net in &group.nets {
                let as_written = written(net);
                if let Err(why) = held_to(&wanted, net) {
                    self.error(&net.place, why);
                } else if seen.contains(&as_written) {
                    self.error(&net.place, names::twice(&group.name, &as_written));
                }
                seen.push(as_written);
            }
        }
    }

    /// That no argument of `arguments`, an instance's that a look alters or
    /// writes whole, is named as the format's keywords of an instance are,
    /// `at` and `doc`, as a file would read it as one.
    fn keywords_of_the_format(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            if [names::AT, names::DOC].contains(&argument.name.as_str()) {
                self.error(
                    &argument.place,
                    format!(
                        "{} is a keyword of the format's, which no type's parameter is named",
                        argument.name
                    ),
                );
            }
        }
    }

    /// That `found`, a query's `keyword`, `where` or `conditions`, at
    /// `place`, is a sum that a file writes: of one axis or more, as one of
    /// none would print as none.
    fn conditions(&mut self, place: &Place, keyword: &str, found: &Conditions) {
        if found.axes.is_empty() && found.added.is_empty() {
            self.error(
                place,
                format!("{keyword} states conditions, one axis or more: unset it to state none"),
            );
            return;
        }
        self.sum(place, &found.axes, &found.added);
    }
}
