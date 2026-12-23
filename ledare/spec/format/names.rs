// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rules of the model's names, of a fixture's parameters' dimensions
//! and of a doc, which the reader holds a file to and the checker holds any
//! model to, as a GUI edits the proto without a file: one statement of each
//! rule, and of its words, for both.
//!
//! A name is the file's own, and no word of the format's can be one: a word
//! stands before `(`, always with its brackets, a keyword before `=`, and a
//! bare name is one that the file binds (docs/stick_format.md, "Words,
//! keywords and names"). So a measure may be named `layout` or `max`, and
//! no word of the format's is reserved. Python's own words are, as Stick's
//! names can't be them: `if`, `in`, `class`, `None`, which no identifier
//! can be, as written or as its characters normalize (NFKC, `ｉｆ` reads as
//! `if`), as a name that the printer writes bare would read as no name;
//! soft keywords, `match`, `case`, `type` and `_`, are names.

use ruff_python_ast::Expr as Py;
use ruff_python_ast::token::TokenKind;
use ruff_python_parser::Mode;
use ruff_text_size::Ranged;

/// The kinds of name that the model's entries take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A fixture, a measurement, a test, a DC state, an activity, a
    /// fixture's parameter, a test's measure: a dict's key, or, where the
    /// file's expressions read it by its bare name, a fixture's parameter
    /// and a test's measure, its label, `level := parameter("V")`.
    Name,
    /// An element of a fixture.
    Element,
    /// A key of a dict by key, a formula's (`Keyed`), which a map's keys are
    /// matched to: any string that a map's key can be, as `currents["VDD"]`
    /// or `coupling["inp"]` reads one, but empty or of control characters.
    Map,
    /// A group of nets, which counts as a net and is named as a circuit's
    /// parts and nets are (`circuit_names::is_name`).
    Group,
}

/// Whether `name` is a name of the format's: a lower-case letter, then
/// lower-case letters, digits and underscores, and an identifier.
pub fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && is_identifier(name)
}

/// Whether `name` is an identifier that reads as itself: Ruff's parser,
/// which normalizes an identifier as Python does (NFKC), reads it alone as
/// a name of the same characters. So none of Python's own words, `if`,
/// `None`, nor what normalizes to one, `ｉｆ`, is one; a soft keyword,
/// `match`, is. Only a text of letters, digits and underscores is parsed,
/// which no parser recurses on.
pub fn is_identifier(name: &str) -> bool {
    if name.is_empty() || !name.chars().all(|c| c == '_' || c.is_alphanumeric()) {
        return false;
    }
    ruff_python_parser::parse_expression(name).is_ok_and(|parsed| {
        matches!(parsed.expr(), Py::Name(read)
            if read.id.as_str() == name && read.range().len().to_usize() == name.len())
    })
}

/// Whether `word` is one of Python's own words, as its lexer reads it: a
/// hard keyword, or `True`, `False` or `None`. Lexing recurses nowhere.
fn is_reserved(word: &str) -> bool {
    let mut lexer = ruff_python_parser::lexer::lex(word, Mode::Expression);
    let kind = lexer.next_token();
    lexer.current_range().len().to_usize() == word.len()
        && (kind.is_non_soft_keyword()
            || matches!(kind, TokenKind::True | TokenKind::False | TokenKind::None))
}

/// Why `name`, an identifier that a file writes bare, a binding's, a
/// reference's or a keyword's, can't be one, if it can't: it is one of
/// Python's own words, as written or as it normalizes, or another name as
/// it normalizes, or no name.
pub fn identifier_refusal(name: &str) -> Option<String> {
    if is_identifier(name) {
        return None;
    }
    if is_reserved(name) {
        return Some(format!(
            "{name} is one of Python's own words, which no name can be: name it otherwise"
        ));
    }
    let shaped = !name.is_empty() && name.chars().all(|c| c == '_' || c.is_alphanumeric());
    let read = shaped
        .then(|| ruff_python_parser::parse_expression(name).ok())
        .flatten()
        .and_then(|parsed| match parsed.expr() {
            Py::Name(read) => Some(read.id.to_string()),
            _ => None,
        });
    Some(match read {
        Some(read) if is_reserved(&read) => format!(
            "{name} reads as {read}, one of Python's own words, which no name can be: name it otherwise"
        ),
        Some(read) => format!("{name} reads as {read}, another name: write {read}"),
        None => format!(
            "{name:?} is no name that a file can write: a name is an identifier, as follower"
        ),
    })
}

/// Whether `name` is an element's name in a fixture: an upper-case letter,
/// then upper-case letters and digits.
pub fn is_element_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Why `name` can't be a key of `what`, of `key`'s kind, if it can't; shown
/// as the printer writes a string where `quoted`, as a file writes a dict's
/// keys and an axis's name, so that it reads back, and by Rust's Debug where
/// it is bare, a formula's name, whose invisible characters Debug shows.
pub fn refusal(name: &str, what: &str, key: Key, quoted: bool) -> Option<String> {
    let shown = if quoted {
        crate::print::quote(name)
    } else {
        format!("{name:?}")
    };
    if key == Key::Name && is_reserved(name) {
        return Some(format!(
            "{shown} is no name of {what}: it is one of Python's own words, which no name can be"
        ));
    }
    let valid = match key {
        Key::Name => is_name(name),
        Key::Element => is_element_name(name),
        Key::Map => !name.is_empty() && !name.chars().any(char::is_control),
        Key::Group => circuit_names::is_name(name),
    };
    if !valid {
        let form = match key {
            Key::Name => {
                "a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
            }
            Key::Element => {
                "an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\""
            }
            Key::Map => "a map's key, a string of no control character, as \"outp\" or \"VDD\"",
            Key::Group => {
                "a letter or an underscore, then letters, digits and underscores, as \"slices\""
            }
        };
        return Some(format!("{shown} is no name of {what}: a name is {form}"));
    }
    None
}

/// What an expectation's value measures, as its label's `{}` follows it
/// (`label_refusal`): `each(...)`'s several measurements, each labelled by
/// its key in the label's `{}`, or one measurement, of a form whose label
/// holds none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measured {
    /// `each(...)`'s several.
    Each,
    /// `worst(...)`'s one, which records the key of the figure nearest
    /// failing.
    Worst,
    /// `is_true(worst(...))`'s one, which records the key of the first
    /// condition that is false.
    FirstFalse,
    /// `sum(...)`'s one.
    Sum,
    /// `greatest(...)`, `least(...)`, `peak_to_peak(...)` or
    /// `greatest_to_least_ratio(...)` over the test's conditions, one a
    /// group: its word.
    OverConditions(&'static str),
    /// `greatest(...)`, `least(...)`, `peak_to_peak(...)` or
    /// `greatest_to_least_ratio(...)` of a collection's figures: its word and
    /// what it gives.
    Reduced(&'static str, &'static str),
    /// One value's, or `is_true(...)`'s.
    One,
}

impl Measured {
    /// Of `found`, by its forms, `each(...)`, `worst(...)`, `sum(...)`,
    /// `greatest(...)`, `least(...)`, `peak_to_peak(...)` and
    /// `greatest_to_least_ratio(...)`, whether a reduction names `over`, and
    /// whether it holds a condition true.
    pub fn of(found: &crate::model::Expectation) -> Measured {
        let reduced = if found.greatest {
            Some(("greatest", "greatest figure"))
        } else if found.least {
            Some(("least", "least figure"))
        } else if found.peak_to_peak {
            Some(("peak_to_peak", "peak-to-peak spread"))
        } else if found.greatest_to_least_ratio {
            Some(("greatest_to_least_ratio", "greatest-to-least ratio"))
        } else {
            None
        };
        let holds = matches!(
            found.limit,
            Some(crate::model::expectation::Limit::IsTrue(_))
        );
        match reduced {
            _ if found.each => Measured::Each,
            _ if found.every && holds => Measured::FirstFalse,
            _ if found.every => Measured::Worst,
            _ if found.sum => Measured::Sum,
            Some((word, _)) if found.over.is_set() => Measured::OverConditions(word),
            Some((word, what)) => Measured::Reduced(word, what),
            None => Measured::One,
        }
    }
}

/// Why `label`, an expectation's whose value `measured` says, can't be
/// one, if it can't: a label is ASCII letters, digits, `_` and `-`, so that
/// a selector, `result:<test>/<label>@<condition>`, and a row's id, which
/// name a line by its label, need no escape of an author's characters; and
/// `{}` where `each(...)`'s key stands, once, in its label alone, as every
/// other form is one measurement, held where `measured` is known, of a
/// value of one form. An empty label is refused apart.
pub fn label_refusal(label: &str, measured: Option<Measured>) -> Option<String> {
    let safe = label
        .replace("{}", "")
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !safe {
        return Some(format!(
            "{} is no label: a label is ASCII letters, digits, _ and -, with {{}} where each(...)'s key stands, as \"dc_gain_at_output_{{}}\"",
            crate::print::quote(label)
        ));
    }
    let measured = measured?;
    let braces = label.matches("{}").count();
    let one = match measured {
        Measured::Each if braces == 1 => return None,
        Measured::Each => {
            return Some(format!(
                "{label}: each(...)'s expectations are each labelled by its key in the label's {{}}, once, as \"{{}}_voltage\""
            ));
        }
        _ if braces == 0 => return None,
        Measured::Worst => {
            "worst(...)'s expectation is one measurement, which records the key of the figure nearest failing beside its label: a label without {}, as \"current_budget\"".to_string()
        }
        Measured::FirstFalse => {
            "worst(...)'s expectation is one measurement, which records the key of the first condition that is false beside its label: a label without {}".to_string()
        }
        Measured::Sum => {
            "sum(...)'s expectation is one measurement, of its figures' sum: a label without {}, as \"ibias_coupling\"".to_string()
        }
        Measured::OverConditions(word) => format!(
            "{word}(...)'s expectation over the test's conditions is one measurement a group, which records the group's condition beside its label: a label without {{}}, as \"spread\""
        ),
        Measured::Reduced(word, what) => format!(
            "{word}(...)'s expectation is one measurement, of its figures' {what}: a label without {{}}, as \"spread\""
        ),
        Measured::One => {
            "an expectation of one value is one measurement: a label without {}, which only each(...)'s label holds, where its key stands, as \"offset\"".to_string()
        }
    };
    Some(format!("{label}: {one}"))
}

/// The keyword of an entry's doc: free text that describes it, literal,
/// kept and shown, without meaning, and its last keyword.
pub const DOC: &str = "doc";

/// The keyword of an instance's own condition, `at = pvt(...)`.
pub const AT: &str = "at";

/// The keywords that an instance's call takes as the format's, beside its
/// type's parameters, each with what it gives: so that no field of a type's
/// parameters may be named so, which an instance couldn't set
/// (`Schema::new`).
pub const INSTANCE: &[(&str, &str)] = &[
    (AT, "its own condition, at = pvt(...)"),
    (DOC, "its doc, doc = \"...\""),
];

/// What a doc is, as its refusals say.
pub const DOC_IS: &str = "a doc describes its entry, which a reader of the file, or a GUI that edits it, shows beside it";

/// Why `doc`, written on an entry, can't be its doc, if it can't: it is
/// blank. A model's empty one is none, as it leaves the field unset.
pub fn doc_refusal(doc: &str) -> Option<String> {
    doc.trim()
        .is_empty()
        .then(|| format!("a blank doc: {DOC_IS}: write it, or leave doc out"))
}

/// The condition's own dimensions, which conditions.py's `sweep` reserves,
/// its fields that an expression reads, `condition().vdd`, and the names of
/// its own axes that a reduction over conditions names, `corner`,
/// `passive_corner`, `temperature` and `supply`: no axis of a block's is
/// named so, so that a report's condition, which records both, reads each
/// as one thing, and `over` and `per` name each axis apart.
pub const CONDITION_OWN: &[&str] = &[
    "corner",
    "passive_corner",
    "temperature_c",
    "supply_scale",
    "use_supply_scale",
    "sample",
    "mismatch",
    "process",
    "vdd",
    "temperature",
    "supply",
];

/// The names of the condition's own axes, as a reduction over conditions
/// names them in `over` and `per`, in the order in which a report's words
/// and a group's identity write them: before the block's own axes.
pub const OWN_AXES: &[&str] = &["corner", "passive_corner", "temperature", "supply"];

/// What a reduction's keywords are, as the reader's refusals say.
pub const OVER_PER: &str = "its keywords are over and per, of a reduction over the test's conditions, as peak_to_peak(op.currents[\"VDD\"], over = \"temperature\", per = [\"corner\", \"supply\"])";

/// What `per` without `over` is refused with.
pub const PER_ALONE: &str = "per names the axes that a reduction over the test's conditions keeps, beside over, which names those that it collapses: write over too, as peak_to_peak(op.currents[\"VDD\"], over = \"temperature\", per = \"corner\")";

/// What `sum(...)` over conditions is refused with.
pub const NO_SUM_OVER: &str = "sum(...) adds a collection's figures, and takes no over or per: a sum over the test's conditions is refused, as its corners are no population; over them a spec reduces with greatest(...), least(...), peak_to_peak(...) or greatest_to_least_ratio(...)";

/// How `keyword`, `over` or `per`, names its axes, as a refusal says.
pub fn axis_names_are(keyword: &str) -> String {
    let what = if keyword == "per" {
        "keeps"
    } else {
        "collapses"
    };
    format!(
        "{keyword} names the axes of the test's conditions that a reduction {what}: an axis's name, \"temperature\", a list of them, [\"corner\", \"supply\"], or a formula of a list of them by its name"
    )
}

/// Why `keyword`, `over` or `per`, of no axis is refused.
pub fn axis_names_empty(keyword: &str) -> String {
    if keyword == "per" {
        "per = [] keeps no axis: leave per out where a reduction keeps none".to_string()
    } else {
        "over = [] collapses no axis: a reduction over conditions collapses one or more".to_string()
    }
}

/// What a formula of a list of axes' names is, as its refusals say.
pub const AXES_FORMULA: &str = "a formula of a list is of axes' names, each a string, as kept = [\"corner\", \"temperature\"], which a reduction's over and per read";

/// What a formula of an empty list is refused with.
pub const AXES_FORMULA_EMPTY: &str = "a formula of a list of axes' names names one or more, as kept = [\"corner\", \"temperature\"]: it is empty";

/// Why a bench binds no list of axes' names.
pub fn axes_in_bench(name: &str) -> String {
    format!(
        "{name} binds a list of axes' names, which a spec's reductions over conditions read: a bench has no expectations"
    )
}

/// What a formula of a list of axes' names is read by, which the checker
/// refuses of any expression.
pub fn axes_read(name: &str) -> String {
    format!(
        "{name} is a list of axes' names, which a reduction over conditions reads as its over or per, as peak_to_peak(op.currents[\"VDD\"], over = \"temperature\", per = {name}), and no expression"
    )
}

/// Why `name` can't be an axis of a block's own, `sweep("iin", ...)`, if it
/// can't: it is a name, as a test's is, and none of the condition's own.
pub fn axis_refusal(name: &str) -> Option<String> {
    if let Some(why) = refusal(name, "an axis", Key::Name, true) {
        return Some(why);
    }
    CONDITION_OWN.contains(&name).then(|| {
        format!(
            "{q_name} is the condition's own: an axis of the block's is named apart from the condition's dimensions and fields, {}",
            crate::diagnostic::listed(CONDITION_OWN),
            q_name = crate::print::quote(name)
        )
    })
}

/// The condition's own names that a column of `points(...)` takes all the
/// same: `supply`, an axis's name that a reduction over conditions names,
/// which a column never is, as a points table is an axis by its own name
/// alone, so that `condition()["supply"]` of a column named so reads it, as
/// before a reduction named the supply.
const COLUMN_TAKES: &[&str] = &["supply"];

/// Why `name` can't be a column of `points(...)`, if it can't: it is a name,
/// as an axis's is, and none of the condition's own dimensions and fields
/// (`CONDITION_OWN` but `COLUMN_TAKES`).
pub fn column_refusal(name: &str) -> Option<String> {
    if let Some(why) = refusal(name, "a column", Key::Name, true) {
        return Some(why);
    }
    let own: Vec<&str> = CONDITION_OWN
        .iter()
        .copied()
        .filter(|own| !COLUMN_TAKES.contains(own))
        .collect();
    own.contains(&name).then(|| {
        format!(
            "{q_name} is the condition's own: a column of points is named apart from the condition's dimensions and fields, {}",
            crate::diagnostic::listed(&own),
            q_name = crate::print::quote(name)
        )
    })
}

/// What `points(...)` with no columns is refused with.
pub const POINTS_COLUMNS_EMPTY: &str =
    "points takes at least one column, as columns = [\"before\", \"after\"]";

/// What `points(...)` with no rows is refused with.
pub const POINTS_ROWS_EMPTY: &str =
    "points takes at least one row, as rows = [[q(\"0 1\"), q(\"7 1\")]]";

/// What a second column of one name in `points(...)` is refused with.
pub fn points_column_twice(name: &str) -> String {
    format!(
        "points has column {} twice: name each column once",
        crate::print::quote(name)
    )
}

/// What a row of `points(axis, ...)` whose length disagrees with `columns` is
/// refused with (`row` is 1-based).
pub fn points_row_len(axis: &str, row: usize, got: usize, columns: &[&str]) -> String {
    let n = columns.len();
    let values = if got == 1 {
        "1 value".to_string()
    } else {
        format!("{got} values")
    };
    let expected = if n == 1 {
        "1 column".to_string()
    } else {
        format!("{n} columns")
    };
    format!(
        "row {row} of points({q_axis}, ...) has {values}, and it has {expected} ({}): give one value per column",
        crate::diagnostic::listed(columns),
        q_axis = crate::print::quote(axis)
    )
}

/// What the form of an earlier version of the format is now written as:
/// each name that an expression read as a scope, by the word that reads it,
/// with its brackets.
pub const RENAMED: &[(&str, &str)] = &[
    ("parameters", "p()"),
    ("requirements", "r()"),
    ("condition", "condition()"),
    ("layout", "layout()"),
    ("process", "process()"),
    ("p", "p()"),
    ("r", "r()"),
];

/// A test's measure as a file writes it, labelled with its name, which its
/// expectations read.
pub const MEASURE_EXAMPLE: &str = "curve := bench().transfer_curve";

/// A test's derived value as a file writes it, labelled with its name, which
/// later derived values and expectations read.
pub const DERIVED_EXAMPLE: &str = "kick := greatest(abs(cycles.cycles[1:].kickback))";

/// A fixture's parameter as a file writes it, labelled with its name, which
/// its elements' values read, and stating its dimension.
pub const PARAMETER_EXAMPLE: &str = "common_mode := parameter(\"V\")";

/// A spec's `only` or `without`, `word`, on its `monte_carlo(...)`, in
/// words that point to a look's (proposals/done/mismatch_budget.md, "Why a
/// look").
pub fn masked_in_a_spec(word: &str) -> String {
    format!(
        "monte_carlo has no keyword {word} in a spec, whose samples vary every device, as the block's use does: a look's query that simulates says which devices vary, as monte_carlo(bench().offset, samples = 30, {word} = [part(\"DUT/M1\")])"
    )
}

/// A look's `wiring_ablation(...)` in a spec, in words that point to a look.
pub const ABLATED_IN_A_SPEC: &str = "wiring_ablation finds what a figure after layout comes of, and is no evidence, so no spec measures it: a look's query that simulates does, as simulate = [wiring_ablation(bench().offset)]";

/// What a second key of one name in `what` is.
pub fn twice(what: &str, name: &str) -> String {
    format!("{what} has {name} twice")
}

/// What a table is, as its refusals say.
pub const TABLE_IS: &str = "a table chooses a value by an axis's value, {0: lowest, 1: middle}[condition()[\"output_case\"]]";

/// What a table of no case is.
pub const TABLE_EMPTY: &str = "a table has a case for each value of its axis, at least one, as {0: lowest, 1: middle}[condition()[\"output_case\"]]: it is empty";

/// What a table's second case of one key is.
pub fn table_twice(key: f64) -> String {
    format!("a table has one case of each key, and this has {key} twice")
}

/// What a dict by key is, as its keys' refusals name it.
pub const KEYED_DICT: &str = "a dict by key";

/// What a dict by key of no entry is, which the reader refuses of a file
/// and the structure of a model.
pub const KEYED_EMPTY: &str = "a dict by key has a value for each key of the collection that it weighs, at least one, as swings = {\"outp\": output_swing, \"clk\": clock_swing}: it is empty";

/// Why a bench binds no dict by key, which the reader refuses of a file and
/// the structure of a model.
pub fn keyed_in_bench(name: &str) -> String {
    format!(
        "{name} binds a dict by key, which a spec's expectations read across a collection: a bench has no expectations"
    )
}

/// What a dict by key is read by, which the checker refuses of any other
/// expression and the runner of anything but a value across a collection.
pub fn keyed_read(name: &str) -> String {
    format!(
        "{name} is a dict by key, which an expectation's value across a collection reads at each of its keys, inside each(...), worst(...), sum(...), greatest(...), least(...), peak_to_peak(...) or greatest_to_least_ratio(...), as sum(abs(layout().coupling[\"inp\"]) * {name})"
    )
}

/// What a bound of each key's own reads, which the reader refuses of
/// anything else.
pub const EACH_LIMIT: &str = "a limit of each key's own is each(...) of a path of a measure's result across a collection with the value's keys, as within(each(point.ratios), each(point.weights), relative = r().max_ratio_error, label = \"ratio_{}\")";

pub use bounds::{ABSOLUTE, FACTOR, RELATIVE};

/// `within`'s keywords of its band's kind, of which it takes one.
pub const BANDS: &[&str] = &[ABSOLUTE, RELATIVE, FACTOR];

/// What `within` takes beside its value and its target, which the reader
/// refuses it without.
pub const WITHIN_TAKES: &str = "within takes its value, its target and one of absolute, relative and factor, the kind of its band: within(vout, q(\"0.9 V\"), absolute = q(\"5 mV\")), within(ratio, target, relative = 0.02) or within(gain, q(\"100 V/V\"), factor = 1.1)";

/// What a bound of each key's own is outside an `each(...)` expectation's
/// limit, which the reader refuses of a file and the checker of a model.
pub const EACH_LIMIT_ALONE: &str = "a limit of each key's own, each(...), is the limit of an expectation whose value is each(...), each key's bound its own: write each(...) for the value too, or a bound for every key";

/// What a dict of `each({...})` is, as its keys' refusals name it.
pub const EACH_DICT: &str = "each({...})'s figures";

/// What `each({...})` of no figure is, which the reader refuses of a file
/// and the checker of a model.
pub const EACH_EMPTY: &str = "each({...}) holds at least one figure, each under its key, as each({\"low\": low.dc_gain, \"high\": high.dc_gain}): it is empty";

/// What a second keyword of one name in a call is: a type's parameter, a
/// fixture's binding.
pub fn given_twice(name: &str) -> String {
    format!("{name} is given twice")
}

/// What an instance's condition that changes nothing is refused with.
pub const PVT_EMPTY: &str = "pvt(...) changes the corner, the temperature or the supply: give one";

/// What a temperature and a supply of a condition are, as their refusals
/// name them.
pub const TEMPERATURE: &str = "a temperature, in degC,";
pub const SUPPLY: &str = "a supply, a fraction of the nominal one,";

/// Why `value`, `what` (`TEMPERATURE`, `SUPPLY`), can't be one, if it can't:
/// a number is finite.
pub fn number_refusal(value: f64, what: &str) -> Option<String> {
    (!value.is_finite()).then(|| not_a_number(what))
}

/// What `what` is, where something else stands for it.
pub fn not_a_number(what: &str) -> String {
    format!("{what} is a number, as 27 or 0.9")
}

/// What `what`, a number written in place, is, where a name, `name`, stands
/// for it: a formula stands where an expression does, and none does here.
pub fn not_written(what: &str, name: &str) -> String {
    let is = if what.contains(" is ") {
        what.to_string()
    } else {
        not_a_number(what)
    };
    format!(
        "{is}, written in place: {name} is a name, and a formula stands where an expression does, which this isn't"
    )
}

/// Why a test can't be named `name`, beside `refusal`'s: its reports add
/// `test_`.
pub fn test_refusal(name: &str) -> Option<String> {
    name.strip_prefix("test_")
        .map(|rest| format!("a test is named without test_, which its reports add: \"{rest}\""))
}

/// Why `dimension` can't be a fixture's parameter's, if it can't: one that
/// its elements' values are checked in, so not `any`, and no level, alone
/// or of a density, as an element's value is in a linear unit.
pub fn dimension_refusal(dimension: &str) -> Option<String> {
    let why = if dimension == quantity::ANY {
        "a fixture's parameter states its dimension, which its elements' values are checked in"
            .to_string()
    } else {
        match quantity::check_dimension(dimension) {
            Err(error) => error.to_string(),
            Ok(()) if quantity::kind(dimension) == Ok("level") => format!(
                "dimension {q_dimension} is a level: state its linear unit's, as \"V/V\" for dB or \"W\" for dBm",
                q_dimension = crate::print::quote(dimension)
            ),
            Ok(()) => return None,
        }
    };
    Some(format!(
        "{q_dimension} is no dimension: {why}",
        q_dimension = crate::print::quote(dimension)
    ))
}

/// The least number of Monte Carlo samples, which a statistic of their
/// spread needs.
pub const LEAST_SAMPLES: u32 = 2;
