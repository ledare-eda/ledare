// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reading a look file's text to its model (proposals/done/looks.md, step 3): its
//! formulas, bound at its top as a spec's are, and then its one call,
//! `look(queries = {...})`, each query a call of `query(...)` that states
//! one source, `test`, `activity` or `simulate`. A child of the reader's
//! module, so that it reads with the reader's own words and shapes; what is
//! a look's alone stands here, and a look's words are refused in a bench
//! and a spec as any word that their files lack.

use circuit_references::INSIDE;
use reference_kinds::{Kind, Reach, Wanted};
use ruff_python_ast::{Expr as Py, ExprCall, Number};
use ruff_text_size::{Ranged, TextRange};

use super::{Reader, Signature, signature, word_of};
use crate::columns::bare;
use crate::diagnostic::{Diagnostic, File};
use crate::expression;
use crate::model::{
    Altered, Binding, Column, Conditions, Expression, Look, MonteCarlo, NetGroup, Query, Reference,
    References, Seeds, Simulate, Simulated, Window, WiringAblation, monte_carlo, query, simulated,
};
use crate::names::{self, Key};
use crate::print;
use crate::references::written;

/// The keywords of a query, in the printer's order (look_print.rs), each
/// optional, and its doc last: its source, then what chooses or plans its
/// calls, then what it exports of them.
const QUERY_KEYWORDS: &[(&str, bool)] = &[
    ("test", false),
    ("activity", false),
    ("simulate", false),
    ("where", false),
    ("conditions", false),
    ("measure", false),
    ("columns", false),
    ("window", false),
    ("keep_bias_point", false),
    ("seeds", false),
    ("named", false),
];

/// A query's sources, of which it states one.
const SOURCES: &[&str] = &["test", "activity", "simulate"];

/// Reads `text`, a look file: its model, or every diagnostic of reading it,
/// in the order of the text.
pub fn read_look(text: &str) -> Result<Look, Vec<Diagnostic>> {
    let mut reader = Reader::new(text, File::Look);
    let look = reader.look_file();
    let look = reader.done(look)?;
    super::within(text, File::Look, print::faults_look(&look))?;
    Ok(look)
}

/// `only` and `without` together, in their words.
pub(crate) const BOTH_MASKS: &str = "monte_carlo states only or without, not both: only lists the devices that draw mismatch, and without those that don't";

/// `without = []`, in its words.
pub(crate) const WITHOUT_NONE: &str = "without = [] leaves out no device, as leaving it out does: leave it out, or write only = [] for samples in which no device draws";

/// Two populations of one measure, in their words.
pub(crate) const ONE_POPULATION: &str = "a measure of simulate is one population, monte_carlo(..., samples = 30) or wiring_ablation(...), of no other";

/// What `only` and `without` list: the devices themselves, and the instances
/// that hold them, by their paths.
pub(crate) const MASKED: Wanted = Wanted {
    what: "each of a mask",
    kinds: &[Kind::Part],
    reach: Reach::Inside,
};

/// What `word`, `only` or `without`, lists, as its refusal of another
/// value says.
fn mask_list(word: &str) -> String {
    if word == "only" {
        "only lists the paths of the devices that draw mismatch, as only = [part(\"DUT/MFN\"), part(\"DUT/MFP\")], or none, only = []".to_string()
    } else {
        "without lists the paths of the devices that draw no mismatch, as without = [part(\"DUT/XC\")]"
            .to_string()
    }
}

/// Why `path` can't follow `listed`, the paths before it in `word`'s list,
/// `only` or `without`: it is one of them, or one of them holds it or it
/// holds one, as a path takes every device under it; none where it can.
pub(crate) fn mask_listed_refusal(word: &str, path: &str, listed: &[&str]) -> Option<String> {
    let under = |inner: &str, outer: &str| {
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with(INSIDE))
    };
    listed.iter().find_map(|&seen| {
        if seen == path {
            Some(names::twice(word, &Kind::Part.written(path)))
        } else if under(path, seen) || under(seen, path) {
            let (outer, inner) = if under(path, seen) {
                (seen, path)
            } else {
                (path, seen)
            };
            Some(format!(
                "{word} lists {} and {}, which is under it: {} takes every device under it",
                Kind::Part.written(outer),
                Kind::Part.written(inner),
                Kind::Part.written(outer)
            ))
        } else {
            None
        }
    })
}

/// What a group of a wiring ablation's `together` lists, by their paths.
pub(crate) const GROUPED: Wanted = Wanted {
    what: "each of a group",
    kinds: &[Kind::Net, Kind::PartPort, Kind::Part],
    reach: Reach::Inside,
};

/// `together = {}`, in its words.
const TOGETHER_NONE: &str = "together names one group of nets or more, as {\"slices\": [net(\"DUT/mid0\"), net(\"DUT/mid1\")]}: leave it out to name none";

/// What the group `name` lists, as its refusal of another value, or of none,
/// says.
pub(crate) fn group_list(name: &str) -> String {
    format!(
        "{name} lists the nets that count as one, at least one, as [net(\"DUT/mid0\"), port(\"DUT.outp\"), part(\"DUT/XD\")]"
    )
}

/// A computed column without a label, in its words: a bare term is named
/// by its vector, and a computed column by its label.
pub(crate) const UNLABELLED: &str = "a computed column is labelled with its name, as vod := v(net(\"outp\")) - v(net(\"outn\")): a bare term, as v(net(\"outp\")), is named by its vector";

impl Reader<'_> {
    /// A look file: its formulas, each bound to its name at the top, and
    /// then its one call of `look`.
    fn look_file(&mut self) -> Option<Look> {
        let (formulas, _, queries) = self.top("look", Reader::look)?;
        Some(Look {
            file_comment: std::mem::take(&mut self.file_comment),
            formulas,
            queries,
            ..Default::default()
        })
    }

    /// The look's queries, of its call `look(queries = {...})`.
    fn look(&mut self, call: &ExprCall) -> Option<Vec<Query>> {
        const LOOK: Signature = signature(0, 0, &[("queries", true)]);
        let bound = self.bind(call, &LOOK)?;
        let expr = bound.keyword("queries")?;
        let entries = self.dict(expr, "queries", Key::Name)?;
        if entries.is_empty() {
            return self.fail(
                expr.range(),
                "a look has one query or more, as queries = {\"slow\": query(test = \"decisions\", ...)}",
            );
        }
        let mut queries = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            match self.query(name, range, value) {
                Some(query) => queries.push(query),
                None => ok = false,
            }
        }
        ok.then_some(queries)
    }

    /// A query, `name`, at `range`, of `expr`, a call of `query(...)`: one
    /// source, and the keywords that it takes.
    fn query(&mut self, name: String, range: TextRange, expr: &Py) -> Option<Query> {
        const QUERY: Signature = Signature {
            doc: true,
            ..signature(0, 0, QUERY_KEYWORDS)
        };
        let (call, _) = self.call_of(expr, &["query"], &format!("query {name}"))?;
        let bound = self.bind(call, &QUERY)?;
        let stated: Vec<(&str, TextRange)> = bound
            .keywords
            .iter()
            .filter(|(keyword, _, _)| SOURCES.contains(keyword))
            .map(|(keyword, at, _)| (*keyword, *at))
            .collect();
        let source = match stated.as_slice() {
            [] => {
                return self.fail(
                    call.range(),
                    format!(
                        "query {name} states its source, one of test = \"...\", activity = \"...\" or simulate = [...]"
                    ),
                );
            }
            [(one, _)] => *one,
            [(first, _), (second, at), ..] => {
                return self.fail(
                    *at,
                    format!(
                        "query {name} states one source, and states {first} and {second}: a look's other queries read the others"
                    ),
                );
            }
        };
        let mut ok = true;
        // What a source takes of the keywords that choose or plan its
        // calls, each refused where its source doesn't.
        for (keyword, at, _) in &bound.keywords {
            let refusal = match (*keyword, source) {
                ("where", "simulate") => Some(
                    "where chooses among the calls of a test or an activity, which exist: a query that simulates plans its calls at conditions = ...",
                ),
                ("conditions", "test" | "activity") => Some(
                    "conditions plan the calls of a query that simulates: a query of a test or an activity chooses among the calls that exist with where = ...",
                ),
                ("measure", "activity" | "simulate") => Some(
                    "measure keeps one of a test's measures, by its label: a query that simulates lists its measures in simulate, and an activity's has none",
                ),
                ("seeds", "activity") => Some(
                    "seeds keep samples of a Monte Carlo population, and an activity's calls are of none: the electromigration pool simulates each activity once at each condition of the block's use",
                ),
                ("named", "activity") => Some(
                    "named keeps the simulations that a measurement type named, and an activity's simulations have no names: leave it out",
                ),
                _ => None,
            };
            if let Some(why) = refusal {
                self.error(*at, why);
                ok = false;
            }
        }
        let read = match source {
            "test" => self
                .reference(bound.keyword("test")?, "a test")
                .map(|test| query::Source::Test(Box::new(test))),
            "activity" => self
                .reference(bound.keyword("activity")?, "an activity")
                .map(|activity| query::Source::Activity(Box::new(activity))),
            _ => self
                .simulate(bound.keyword("simulate")?)
                .map(|simulate| query::Source::Simulate(Box::new(simulate))),
        };
        let conditions = |reader: &mut Self, keyword: &str| match bound.keyword(keyword) {
            Some(expr) => reader.sum(expr).map(|(axes, added)| {
                Some(Conditions {
                    axes,
                    added,
                    ..Default::default()
                })
            }),
            None => Some(None),
        };
        let chosen = conditions(self, "where");
        let planned = conditions(self, "conditions");
        let measure = match bound.keyword("measure") {
            Some(expr) => self.reference(expr, "a measure of the test").map(Some),
            None => Some(None),
        };
        let columns = match bound.keyword("columns") {
            Some(expr) => self.columns(expr),
            None => Some(Vec::new()),
        };
        let window = match bound.keyword("window") {
            Some(expr) => self.window(expr).map(Some),
            None => Some(None),
        };
        let keep_bias_point = match bound.keyword("keep_bias_point") {
            Some(expr) => self.flag(expr, "keep_bias_point").map(|flag| flag.value),
            None => Some(false),
        };
        let seeds = match bound.keyword("seeds") {
            Some(expr) => self.seeds(expr).map(Some),
            None => Some(None),
        };
        let named = match bound.keyword("named") {
            Some(expr) => self.named(expr),
            None => Some(Vec::new()),
        };
        let (read, chosen, planned, measure) = (read?, chosen?, planned?, measure?);
        let (columns, window, keep_bias_point) = (columns?, window?, keep_bias_point?);
        let (seeds, named) = (seeds?, named?);
        ok.then(|| Query {
            name,
            place: self.place(range).into(),
            source: Some(read),
            r#where: chosen.into(),
            conditions: planned.into(),
            measure: measure.into(),
            columns,
            window: window.into(),
            keep_bias_point,
            seeds: seeds.into(),
            named,
            doc: bound.doc,
            ..Default::default()
        })
    }

    /// `expr` as a look's expression, a column's or a formula's, which
    /// converts in the look's mode, where `v` and `i` name vectors and
    /// `phase`, `real` and `imag` are called (`expression::look_tree`).
    pub(super) fn look_expression(&mut self, expr: &Py) -> Option<Expression> {
        let range = expr.range();
        let expression = Expression {
            text: self.text[range.start().to_usize()..range.end().to_usize()].to_string(),
            place: self.place(range).into(),
            ..Default::default()
        };
        match expression::look_tree(&expression) {
            Ok(_) => Some(expression),
            Err(errors) => {
                for (at, message) in errors {
                    self.diagnostics
                        .push(Diagnostic::new(self.file, at, message));
                }
                None
            }
        }
    }

    /// A query's columns, `[v(net("clk")), vod := v(net("outp")) - v(net("outn"))]`: each
    /// a bare term, named by the vector that it names, or labelled with its
    /// name, each name once; none of `[]`, as of no `columns`.
    fn columns(&mut self, expr: &Py) -> Option<Vec<Column>> {
        let Py::List(list) = expr else {
            return self.fail(
                expr.range(),
                "columns is a list of terms and labelled expressions, as [v(net(\"outp\")), vod := v(net(\"outp\")) - v(net(\"outn\"))]",
            );
        };
        let mut columns = Vec::new();
        let mut named: Vec<String> = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            let (label, value) = match item {
                Py::Named(labelled) => {
                    let Py::Name(name) = &*labelled.target else {
                        self.error(labelled.target.range(), "`:=` labels with a name");
                        ok = false;
                        continue;
                    };
                    let id = name.id.to_string();
                    if let Some(why) = self
                        .identifier_refusal(&id, name.range)
                        .or_else(|| names::refusal(&id, "columns", Key::Name, false))
                    {
                        self.error(name.range, why);
                        ok = false;
                        continue;
                    }
                    (Some((id, name.range)), &*labelled.value)
                }
                other => (None, other),
            };
            let Some(value) = self.look_expression(value) else {
                ok = false;
                continue;
            };
            // A bare term is named by its vector, a computed column by its
            // label, and two columns of one name are one.
            let name = match (&label, bare(&value)) {
                (Some((id, _)), _) => id.clone(),
                (None, Some(vector)) => vector.written(),
                (None, None) => {
                    self.error(item.range(), UNLABELLED);
                    ok = false;
                    continue;
                }
            };
            if named.contains(&name) {
                self.error(item.range(), names::twice("columns", &name));
                ok = false;
                continue;
            }
            named.push(name);
            let (name, place) = match label {
                Some((id, at)) => (id, Some(self.place(at))),
                None => (String::new(), None),
            };
            columns.push(Column {
                value: value.into(),
                name,
                place: place.into(),
                ..Default::default()
            });
        }
        ok.then_some(columns)
    }

    /// A query's window, `(start, stop)`, each an expression.
    fn window(&mut self, expr: &Py) -> Option<Window> {
        let pair = "window is the range of a plot's axis that a query exports, its start and its stop, as window = (period, 2 * period)";
        let Py::Tuple(tuple) = expr else {
            return self.fail(expr.range(), pair);
        };
        let [start, stop] = &tuple.elts[..] else {
            return self.fail(tuple.range, pair);
        };
        let (start, stop) = (self.expression(start, false), self.expression(stop, false));
        Some(Window {
            start: start?.into(),
            stop: stop?.into(),
            place: self.place(tuple.range).into(),
            ..Default::default()
        })
    }

    /// A query's seeds, `[17]`: each a sample's number, from 1, once, and
    /// one or more.
    fn seeds(&mut self, expr: &Py) -> Option<Seeds> {
        let what =
            "seeds keeps samples of each Monte Carlo population by their numbers, as seeds = [17]";
        let Py::List(list) = expr else {
            return self.fail(expr.range(), what);
        };
        if list.elts.is_empty() {
            return self.fail(
                list.range,
                "seeds keeps one sample or more, as seeds = [17]: leave it out to keep every one",
            );
        }
        let mut values: Vec<u32> = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            let seed = match item {
                Py::NumberLiteral(number) => match &number.value {
                    Number::Int(int) => int
                        .as_u64()
                        .and_then(|value| u32::try_from(value).ok())
                        .filter(|value| *value >= 1),
                    _ => None,
                },
                _ => None,
            };
            let Some(seed) = seed else {
                let why = "a seed is a sample's number, a whole number from 1, as 17";
                self.error(
                    item.range(),
                    match item {
                        Py::Name(name) => names::not_written(why, &name.id),
                        _ => why.to_string(),
                    },
                );
                ok = false;
                continue;
            };
            if values.contains(&seed) {
                self.error(item.range(), names::twice("seeds", &seed.to_string()));
                ok = false;
                continue;
            }
            values.push(seed);
        }
        ok.then(|| Seeds {
            values,
            place: self.place(list.range).into(),
            ..Default::default()
        })
    }

    /// A query's named simulations, `["code 3071"]`, each a string, once,
    /// and one or more.
    fn named(&mut self, expr: &Py) -> Option<Vec<Reference>> {
        let Py::List(list) = expr else {
            return self.fail(
                expr.range(),
                "named keeps simulations by the names that their types gave them, as named = [\"code 3071\"]",
            );
        };
        if list.elts.is_empty() {
            return self.fail(
                list.range,
                "named keeps one simulation or more, as named = [\"code 3071\"]: leave it out to keep every one",
            );
        }
        let mut found: Vec<Reference> = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            let Some(reference) = self.reference(item, "a simulation's name") else {
                ok = false;
                continue;
            };
            if let Some(why) = named_refusal(&reference.name) {
                self.error(item.range(), why);
                ok = false;
            } else if found.iter().any(|seen| seen.name == reference.name) {
                self.error(item.range(), names::twice("named", &reference.name));
                ok = false;
            } else {
                found.push(reference);
            }
        }
        ok.then_some(found)
    }

    /// A Monte Carlo population's `only` or `without`, `word`, the parts of
    /// `expr`, each an instance or a device by its path from the testbench
    /// (`MASKED`), each once and none under another, sorted; `only = []` and no `without = []`, which says what
    /// leaving it out says.
    fn mask(&mut self, word: &str, expr: &Py) -> Option<References> {
        let Py::List(list) = expr else {
            return self.fail(expr.range(), mask_list(word));
        };
        if list.elts.is_empty() && word == "without" {
            return self.fail(list.range, WITHOUT_NONE);
        }
        let mut names: Vec<Reference> = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            let what = format!("each of {word}");
            let Some(path) = self.referred(item, &what, MASKED.kinds, MASKED.reach) else {
                ok = false;
                continue;
            };
            let listed: Vec<&str> = names.iter().map(|seen| seen.name.as_str()).collect();
            if let Some(why) = mask_listed_refusal(word, &path.name, &listed) {
                self.error(item.range(), why);
                ok = false;
                continue;
            }
            names.push(path);
        }
        names.sort_by(|a, b| a.name.cmp(&b.name));
        ok.then(|| References {
            names,
            place: self.place(list.range).into(),
            ..Default::default()
        })
    }

    /// A query's measures that it plans, `[bench().decisions, ...]`: each
    /// once by the name that it is known by, its label or its instance's.
    fn simulate(&mut self, expr: &Py) -> Option<Simulate> {
        let what =
            "simulate lists the measures that the look's own pool plans, as [bench().decisions]";
        let Py::List(list) = expr else {
            return self.fail(expr.range(), what);
        };
        if list.elts.is_empty() {
            return self.fail(
                list.range,
                "simulate lists one measure or more, as [bench().decisions]",
            );
        }
        let mut measures: Vec<Simulated> = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            let (label, value) = match item {
                Py::Named(named) => {
                    let Py::Name(name) = &*named.target else {
                        self.error(named.target.range(), "`:=` labels with a name");
                        ok = false;
                        continue;
                    };
                    let id = name.id.to_string();
                    if let Some(why) = self
                        .identifier_refusal(&id, name.range)
                        .or_else(|| names::refusal(&id, "measures", Key::Name, false))
                    {
                        self.error(name.range, why);
                        ok = false;
                        continue;
                    }
                    (Some((id, name.range)), &*named.value)
                }
                other => (None, other),
            };
            let Some(measure) = self.simulated(label, item.range(), value) else {
                ok = false;
                continue;
            };
            let known = simulated_name(&measure).to_string();
            if measures
                .iter()
                .any(|seen| simulated_name(seen) == known.as_str())
            {
                self.error(
                    item.range(),
                    format!(
                        "{}: label one of them, as other := bench().{known}",
                        names::twice("simulate", &known)
                    ),
                );
                ok = false;
                continue;
            }
            measures.push(measure);
        }
        ok.then(|| Simulate {
            measures,
            place: self.place(list.range).into(),
            ..Default::default()
        })
    }

    /// A measure of a query that simulates, labelled `label` where it is,
    /// at `range`, of `expr`: `bench().<name>`, `altered(...)` or an
    /// instance written whole, each alone, as `monte_carlo(..., samples
    /// = n)` or as `wiring_ablation(...)`.
    fn simulated(
        &mut self,
        label: Option<(String, TextRange)>,
        range: TextRange,
        expr: &Py,
    ) -> Option<Simulated> {
        let forms = "a measure of simulate is bench().<instance>, altered(bench().<instance>, ...) or an instance written whole, each alone, as monte_carlo(..., samples = 30) or as wiring_ablation(...)";
        let mut ablation = None;
        let (inner, population) = match expr {
            Py::Call(call) if word_of(call) == Some("monte_carlo") => {
                let bound = self.bind(
                    call,
                    &signature(
                        1,
                        1,
                        &[("samples", true), ("only", false), ("without", false)],
                    ),
                )?;
                let samples = bound.keyword("samples")?;
                let count = match samples {
                    Py::NumberLiteral(number) => match &number.value {
                        Number::Int(int) => int
                            .as_u64()
                            .and_then(|count| u32::try_from(count).ok())
                            .filter(|count| *count >= names::LEAST_SAMPLES),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(count) = count else {
                    let what = "samples is a whole number of samples, at least 2, as 30";
                    return self.fail(
                        samples.range(),
                        match samples {
                            Py::Name(name) => names::not_written(what, &name.id),
                            _ => what.to_string(),
                        },
                    );
                };
                let mask = match (bound.keyword("only"), bound.keyword("without")) {
                    (Some(_), Some(without)) => {
                        let at = bound
                            .keywords
                            .iter()
                            .rev()
                            .find(|(word, _, _)| matches!(*word, "only" | "without"))
                            .map_or(without.range(), |(_, at, _)| *at);
                        return self.fail(at, BOTH_MASKS);
                    }
                    (Some(only), None) => {
                        Some(monte_carlo::Mask::Only(Box::new(self.mask("only", only)?)))
                    }
                    (None, Some(without)) => Some(monte_carlo::Mask::Without(Box::new(
                        self.mask("without", without)?,
                    ))),
                    (None, None) => None,
                };
                let population = MonteCarlo {
                    samples: count,
                    place: self.place(call.range()).into(),
                    mask,
                    ..Default::default()
                };
                (bound.positional[0], Some(population))
            }
            Py::Call(call) if word_of(call) == Some("wiring_ablation") => {
                let bound = self.bind(
                    call,
                    &signature(1, 1, &[("together", false), ("largest", false)]),
                )?;
                let together = match bound.keyword("together") {
                    Some(given) => self.together(given)?,
                    None => Vec::new(),
                };
                let largest = match bound.keyword("largest") {
                    Some(given) => self.largest(given)?,
                    None => 0,
                };
                ablation = Some(WiringAblation {
                    place: self.place(call.range()).into(),
                    largest,
                    together,
                    ..Default::default()
                });
                (bound.positional[0], None)
            }
            other => (other, None),
        };
        let labelled = |reader: &mut Self, what: &str| -> Option<()> {
            if label.is_none() {
                return reader.fail(
                    inner.range(),
                    format!("{what} is labelled with the name that its calls are known by, as top := {what}"),
                );
            }
            Some(())
        };
        let measure = match inner {
            Py::Call(call) if word_of(call) == Some("altered") => {
                labelled(self, "altered(...)")?;
                simulated::Measure::Altered(Box::new(self.altered(call)?))
            }
            Py::Call(call)
                if matches!(
                    word_of(call),
                    Some("monte_carlo" | "gradients" | "wiring_ablation")
                ) =>
            {
                let word = word_of(call).expect("a word");
                let why = if word == "gradients" {
                    "simulate plans Monte Carlo samples, and no gradients' cases, which the drawn layout's fingers shift: a query of the test that measures them reads them"
                } else {
                    ONE_POPULATION
                };
                return self.fail(call.func.range(), why);
            }
            Py::Call(call)
                if matches!(&*call.func, Py::Name(_)) && word_of(call) != Some("bench") =>
            {
                labelled(self, "an instance written whole")?;
                // As a bench writes one, its doc too, which an instance copied
                // from the bench keeps.
                let instance = self.instance(String::new(), inner.range(), inner)?;
                simulated::Measure::Written(Box::new(instance))
            }
            Py::Attribute(_) => {
                simulated::Measure::Instance(Box::new(self.measurement_reference(inner)?))
            }
            other => return self.fail(other.range(), forms),
        };
        let (name, place) = match label {
            Some((name, at)) => (name, self.place(at)),
            None => (String::new(), self.place(range)),
        };
        Some(Simulated {
            name,
            place: place.into(),
            measure: Some(measure),
            monte_carlo: population.into(),
            wiring_ablation: ablation.into(),
            ..Default::default()
        })
    }

    /// A wiring ablation's `together`, `expr`: a dict of its groups by name,
    /// each a list of one or more of `GROUPED`, each once.
    fn together(&mut self, expr: &Py) -> Option<Vec<NetGroup>> {
        let entries = self.dict(expr, "together", Key::Group)?;
        if entries.is_empty() {
            return self.fail(expr.range(), TOGETHER_NONE);
        }
        let mut groups = Vec::new();
        let mut ok = true;
        for (name, at, value) in entries {
            let items = match value {
                Py::List(list) if !list.elts.is_empty() => &list.elts,
                _ => {
                    self.error(value.range(), group_list(&name));
                    ok = false;
                    continue;
                }
            };
            let what = format!("each of {name}");
            let mut nets: Vec<Reference> = Vec::new();
            for item in items {
                let Some(found) = self.referred(item, &what, GROUPED.kinds, GROUPED.reach) else {
                    ok = false;
                    continue;
                };
                let as_written = written(&found);
                if nets.iter().any(|seen| written(seen) == as_written) {
                    self.error(item.range(), names::twice(&name, &as_written));
                    ok = false;
                    continue;
                }
                nets.push(found);
            }
            groups.push(NetGroup {
                name,
                place: self.place(at).into(),
                nets,
                ..Default::default()
            });
        }
        ok.then_some(groups)
    }

    /// A wiring ablation's `largest`, `expr`: a whole number of classes, one
    /// or more.
    fn largest(&mut self, expr: &Py) -> Option<u32> {
        let found = match expr {
            Py::NumberLiteral(number) => match &number.value {
                Number::Int(int) => int
                    .as_u64()
                    .and_then(|count| u32::try_from(count).ok())
                    .filter(|count| *count > 0),
                _ => None,
            },
            _ => None,
        };
        if found.is_none() {
            let what = "largest is a whole number of classes of capacitance, at least 1, as 40";
            return self.fail(
                expr.range(),
                match expr {
                    Py::Name(name) => names::not_written(what, &name.id),
                    _ => what.to_string(),
                },
            );
        }
        found
    }

    /// `altered(bench().<name>, testbench(...), keyword = ..., at = pvt(...))`:
    /// the instance, the parameters of its fixture that `testbench(...)`,
    /// written without a fixture, replaces, those of its type that its
    /// keywords replace, and its condition of its own; one of them at least.
    fn altered(&mut self, call: &ExprCall) -> Option<Altered> {
        let takes = "altered takes the bench's instance, bench().<instance>, then, where it replaces its fixture's parameters, testbench(...) of them, as altered(bench().kick, testbench(difference = q(\"1e-3 V\")))";
        let any = Signature {
            others: true,
            ..signature(1, 2, &[])
        };
        let bound = self.bind(call, &any)?;
        let instance = self.measurement_reference(bound.positional[0]);
        let fixture = match bound.positional.get(1) {
            None => Some(Vec::new()),
            Some(Py::Call(given)) if word_of(given) == Some("testbench") => {
                if !given.arguments.args.is_empty() {
                    return self.fail(
                        given.arguments.args[0].range(),
                        "testbench(...) in altered(...) replaces parameters of the instance's own fixture, and names none: write their keywords alone",
                    );
                }
                let keywords = Signature {
                    others: true,
                    ..signature(0, 0, &[])
                };
                let given_bound = self.bind(given, &keywords)?;
                if given_bound.keywords.is_empty() {
                    return self.fail(
                        given.range(),
                        "testbench() replaces no parameter: leave it out",
                    );
                }
                let mut parameters = Vec::new();
                let mut ok = true;
                for (keyword, at, value) in &given_bound.keywords {
                    match self.expression(value, false) {
                        Some(value) => parameters.push(Binding {
                            name: keyword.to_string(),
                            place: self.place(*at).into(),
                            value: value.into(),
                            ..Default::default()
                        }),
                        None => ok = false,
                    }
                }
                ok.then_some(parameters)
            }
            Some(other) => return self.fail(other.range(), takes),
        };
        let mut arguments = Vec::new();
        let mut at = None;
        let mut ok = true;
        for (keyword, keyword_range, value) in &bound.keywords {
            if *keyword == names::AT {
                match self.condition_override(value) {
                    Some(read) => at = Some(read),
                    None => ok = false,
                }
                continue;
            }
            match self.argument(keyword, *keyword_range, value) {
                Some(argument) => arguments.push(argument),
                None => ok = false,
            }
        }
        let (instance, fixture) = (instance?, fixture?);
        if !ok {
            return None;
        }
        if arguments.is_empty() && fixture.is_empty() && at.is_none() {
            return self.fail(
                call.range(),
                format!(
                    "altered(...) replaces one parameter or more: measure bench().{} alone as the bench does",
                    instance.name
                ),
            );
        }
        Some(Altered {
            instance: instance.into(),
            place: self.place(call.range()).into(),
            arguments,
            fixture,
            at: at.into(),
            ..Default::default()
        })
    }
}

/// The name that a measure of a query that simulates is known by: its
/// label, or its instance's name in the bench.
pub(crate) fn simulated_name(measure: &Simulated) -> &str {
    if !measure.name.is_empty() {
        return &measure.name;
    }
    match &measure.measure {
        Some(simulated::Measure::Instance(instance)) => &instance.name,
        Some(simulated::Measure::Altered(altered)) => &altered.instance.name,
        _ => "",
    }
}

/// Why `name`, a simulation's that a query keeps, can't be one: empty, or
/// of a control character.
pub(crate) fn named_refusal(name: &str) -> Option<String> {
    (name.is_empty() || name.chars().any(char::is_control)).then(|| {
        format!(
            "{} is no simulation's name: write the name that its type gave it, without control characters",
            print::quote(name)
        )
    })
}
