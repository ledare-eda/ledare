//! The words that every family of lines writes, as table.py writes them
//! (proposals/done/signoff_table_in_rust.md, "MR 3: the shared words"): a ratio
//! to two significant figures (`ratio`), the natural order of items
//! (`natural`), lists in words (`and`, `named`), a line's sentences joined
//! (`join`), a failing test's words (`fails`, `failing`), what the spec
//! refuses and the hooks that a check read (`refusals`, `hooks`), a check's
//! title, a figure's unit and source, a guideline's purposes, and the lines
//! made of them. Each function that writes a sentence gives its words and
//! the structure that signoff_table.proto keeps beside them in one value, a
//! `Sentence`, so that the two can't drift.
//!
//! A word that Python's behaviour shapes is Python's: a float's format by
//! `python_format`, `round` by `python_round`, a str's whitespace by
//! `python_format::is_space`, a name's digits by `signoff_items`. Where
//! table.py raises, the function refuses, in the words of Python's
//! exception.

use std::collections::HashMap;

use python_format::{format_fixed, is_space, repr};
use rules_rust_proto::drc::{GuidelinePurpose, PurposeAttribution};
use signoff_items::{DEFAULT_MAX_DIGITS, Digits, NamePart, NotAnInt, Unicode};
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, CheckedBy, Failure, LeftOut, Line, Note, Purpose, Rating, Sentence, Source,
    left_out::Whose, sentence::Of,
};

use crate::python_round::round;

#[cfg(test)]
#[path = "words_tests.rs"]
pub(crate) mod tests;

/// A line that the table neither lists nor counts (table.py's `UNLISTED`),
/// which `lines` drops: signoff_table.proto has no rating for it, as no
/// kept line has it, so a line made here carries the unspecified one until
/// it is dropped.
pub const UNLISTED: Rating = Rating::RATING_UNSPECIFIED;

/// Ledare's layer of wells, as the high-voltage wells' line names it
/// (`_WELL`).
pub const WELL: &str = "nwell";

/// `value`, a ratio to a figure, to two significant figures, as table.py's
/// `ratio` writes it: "0.88", "1.0", "0.077", "3.7", "12"; "∞" for one
/// infinitely over its figure, and for a negative infinity too, as table.py
/// writes it. Refused, in Python's words, where table.py raises: a NaN, and
/// a value whose rounding overflows a double.
pub fn ratio(value: f64) -> Result<String, String> {
    if value.is_infinite() {
        return Ok("∞".to_string());
    }
    if value == 0.0 {
        return Ok("0".to_string());
    }
    if value.is_nan() {
        // `math.floor(math.log10(nan))`.
        return Err("cannot convert float NaN to integer".to_string());
    }
    let rounded = round(value, 1 - floor_log10(value.abs()))?;
    if rounded == 0.0 {
        return Ok("0".to_string());
    }
    let places = (1 - floor_log10(rounded.abs())).max(0);
    Ok(format_fixed(
        rounded,
        usize::try_from(places).expect("a count of places"),
    ))
}

/// `math.floor(math.log10(x))` of a positive finite `x`, by the platform's
/// `log10`, as CPython's `math.log10` calls it.
fn floor_log10(x: f64) -> i64 {
    x.log10().floor() as i64
}

/// The most of `values`, as Python's `max` takes it: the first, replaced
/// only by one strictly greater, so that a NaN first stays and a NaN later
/// is passed over; refused of none, in Python's words.
pub fn python_max(values: impl IntoIterator<Item = f64>) -> Result<f64, String> {
    values
        .into_iter()
        .reduce(|most, value| if value > most { value } else { most })
        .ok_or_else(|| "max() iterable argument is empty".to_string())
}

/// The least of `values`, as Python's `min` takes it (`python_max`).
pub fn python_min(values: impl IntoIterator<Item = f64>) -> Result<f64, String> {
    values
        .into_iter()
        .reduce(|least, value| if value < least { value } else { least })
        .ok_or_else(|| "min() iterable argument is empty".to_string())
}

/// `words` in a list: "a", "a and b", "a, b and c" (`_and`).
pub fn and<S: AsRef<str>>(words: &[S]) -> String {
    match words {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            format!("{} and {}", rest.join(", "), last.as_ref())
        }
    }
}

/// `text` as code: "`M1`" (`_code`).
pub fn code(text: &str) -> String {
    format!("`{text}`")
}

/// `text` without the whitespace at its ends, as Python's `str.strip()`
/// takes it.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `parts`, sentences each, joined by ". ", each stripped and without its
/// last full stops, an empty one left out (`_join`).
pub fn join<S: AsRef<str>>(parts: &[S]) -> String {
    parts
        .iter()
        .map(|part| strip(part.as_ref()))
        .filter(|part| !part.is_empty())
        .map(|part| part.trim_end_matches('.'))
        .collect::<Vec<_>>()
        .join(". ")
}

/// `items`, each as code, the first `most` and how many more where there
/// are more than one more (`_named`).
pub fn named<S: AsRef<str>>(items: &[S], most: usize) -> String {
    let named: Vec<String> = items.iter().map(|item| code(item.as_ref())).collect();
    if named.len() > most + 1 {
        return format!(
            "{} and {} more",
            named[..most].join(", "),
            named.len() - most
        );
    }
    and(&named)
}

/// An item's place in the natural order of items (`_natural`): its parts
/// as Python's `re.split(r"(\d+)", item)` splits them, text and numbers in
/// turn, from text to text, "" where there is none, each number by its
/// value, so that M9 comes before M10. Two items whose parts are alike,
/// "M1" and "M01", tie.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Natural(Vec<NamePart>);

/// `item`'s place in the natural order (`Natural`), its digits read as
/// Python 3.12's `re` and `str.isdigit` read them; refused where Python's
/// `int` refuses a part, a run of other digits ("²") or a number of more
/// digits than it reads, in its words.
pub fn natural(item: &str) -> Result<Natural, String> {
    let parts = signoff_items::natural(item, &Unicode).map_err(|NotAnInt(part)| {
        let count = part.chars().count();
        if part
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || Unicode.decimal(c).is_some())
        {
            format!(
                "Exceeds the limit ({DEFAULT_MAX_DIGITS} digits) for integer string \
                 conversion: value has {count} digits; use sys.set_int_max_str_digits() \
                 to increase the limit"
            )
        } else {
            format!("invalid literal for int() with base 10: {}", repr(&part))
        }
    })?;
    let mut key = Vec::with_capacity(parts.len() + 2);
    for part in parts {
        let number = matches!(part, NamePart::Number(..));
        // Text stands at the even places, numbers at the odd ones.
        if number == (key.len() % 2 == 0) {
            key.push(NamePart::Text(String::new()));
        }
        key.push(part);
    }
    if key.len() % 2 == 0 {
        key.push(NamePart::Text(String::new()));
    }
    Ok(Natural(key))
}

/// `items` in natural order, as Python's `sorted(items, key=_natural)`
/// orders a list: those that tie in the order that they came, as Python's
/// sort is stable. Refused where an item's key is (`natural`), every key
/// read first, as Python's `sorted` reads them.
pub fn natural_sorted(items: Vec<String>) -> Result<Vec<String>, String> {
    let mut keyed = items
        .into_iter()
        .map(|item| Ok((natural(&item)?, item)))
        .collect::<Result<Vec<_>, String>>()?;
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(keyed.into_iter().map(|(_, item)| item).collect())
}

/// The distinct `items` in natural order, as table.py's `sorted({...},
/// key=_natural)` orders a set, but those that tie, "M1" and "M01", by
/// their code points: a set's order is its strings' hashes', which
/// `PYTHONHASHSEED` varies from run to run, so that table.py has no one
/// order of them (proposals/done/signoff_table_in_rust.md, "Parity hazards").
pub fn natural_set(items: impl IntoIterator<Item = String>) -> Result<Vec<String>, String> {
    let mut seen = std::collections::HashSet::new();
    let mut keyed = items
        .into_iter()
        .filter(|item| seen.insert(item.clone()))
        .map(|item| Ok((natural(&item)?, item)))
        .collect::<Result<Vec<_>, String>>()?;
    keyed.sort();
    Ok(keyed.into_iter().map(|(_, item)| item).collect())
}

/// A sentence of `words` and what it says.
pub fn sentence(words: String, of: impl Into<Of>) -> Sentence {
    Sentence {
        words,
        of: Some(of.into()),
        ..Sentence::default()
    }
}

/// A sentence that says what its words say alone: a lead ("No
/// violations"), or a family's own sentence.
pub fn note(words: impl Into<String>) -> Sentence {
    sentence(words.into(), Note::default())
}

/// The words of `sentences`, as table.py's lists of parts hold them.
pub fn words(sentences: &[Sentence]) -> Vec<&str> {
    sentences.iter().map(|s| s.words.as_str()).collect()
}

/// The words of a str of the Python's, `bytes`, its code points as a
/// crate gives them back: a judge's words, a refusal's, a name that the
/// crate `guidelines` gives. Every str that the table gives a crate is
/// UTF-8, so its words are.
pub(crate) fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A line of `check`, checked by `by`, rated `rating`, whose result is its
/// `sentences` joined (`Line(check, by, _join(parts), rating)`), in Rules;
/// its family, key and what follows its rating the caller's.
pub fn line(check: &str, by: &str, sentences: Vec<Sentence>, rating: Rating) -> Line {
    Line {
        check: check.to_string(),
        by: by.to_string(),
        basis: Basis::RULE.into(),
        rating: rating.into(),
        result: join(&words(&sentences)),
        joined: true,
        sentences,
        ..Line::default()
    }
}

/// A line whose result is the words of its one `sentence` as they are,
/// not joined (`Line(check, by, words, rating)`): `joined` where joining
/// them would leave them as they are.
pub fn single(check: &str, by: &str, sentence: Sentence, rating: Rating) -> Line {
    let joined = join(&[&sentence.words]) == sentence.words;
    Line {
        check: check.to_string(),
        by: by.to_string(),
        basis: Basis::RULE.into(),
        rating: rating.into(),
        result: sentence.words.clone(),
        joined,
        sentences: vec![sentence],
        ..Line::default()
    }
}

/// A check's result where its test fails: what fails it, as the test says
/// it, "Fails: <problem>; <problem>" (`_fails`).
pub fn fails(problems: &[String]) -> Sentence {
    sentence(
        format!("Fails: {}", problems.join("; ")),
        Failure {
            problems: problems.to_vec(),
            ..Failure::default()
        },
    )
}

/// The line of a check whose test fails, `problems`: Not OK (`_failing`).
pub fn failing(check: &str, by: &str, problems: &[String]) -> Line {
    single(check, by, fails(problems), Rating::NOT_OK)
}

/// A hazard's figures' source, and whether it states them as a guideline:
/// "SkyWater's ranges, a guideline" (`_qualified`).
pub fn qualified(source: &str, guideline: bool) -> (String, Source) {
    let words = format!("{source}{}", if guideline { ", a guideline" } else { "" });
    let structure = Source {
        words: source.to_string(),
        guideline,
        ..Source::default()
    };
    (words, structure)
}

/// The DC states and the activities that a check read, by their methods'
/// names, "the DC state midway and the activities slewing and settling"
/// (`_hooks`); and both in `by`'s structure.
pub fn hooks(states: &[String], activities: &[String], by: &mut CheckedBy) -> String {
    by.states.extend(states.iter().cloned());
    by.activities.extend(activities.iter().cloned());
    let mut parts = Vec::new();
    if !states.is_empty() {
        let s = if states.len() > 1 { "s" } else { "" };
        parts.push(format!("the DC state{s} {}", and(states)));
    }
    if !activities.is_empty() {
        let ies = if activities.len() > 1 { "ies" } else { "y" };
        parts.push(format!("the activit{ies} {}", and(activities)));
    }
    and(&parts)
}

/// What a check left out as the spec refuses it, with the spec's reasons:
/// "No DC state: \"<why>\", as the spec says" (`_refusals`).
pub fn refusals(no_operating_point: &str, no_activity: &str) -> Vec<Sentence> {
    [("DC state", no_operating_point), ("activity", no_activity)]
        .into_iter()
        .filter(|(_, why)| !why.is_empty())
        .map(|(what, why)| {
            sentence(
                format!("No {what}: \"{why}\", as the spec says"),
                LeftOut {
                    what: vec![what.to_string()],
                    why: why.to_string(),
                    whose: Whose::SPEC.into(),
                    ..LeftOut::default()
                },
            )
        })
        .collect()
}

/// A unit as the table writes it: "µm" of "um", "µm²" of "um^2" (`_unit`).
pub fn unit(unit: &str) -> &str {
    match unit {
        "um" => "µm",
        "um^2" => "µm²",
        unit => unit,
    }
}

/// The checks' keys whose words aren't the key's (`_TITLES`).
const TITLES: [(&str, &str); 8] = [
    ("drc", "DRC"),
    ("high_voltage_wells", "High-voltage wells"),
    ("mos_capacitor_area", "MOS capacitors' gate area"),
    ("routing_over_resistors", "Routing over resistors"),
    ("self_heating", "Self-heating"),
    ("source_tap_distance", "Source's distance to its taps"),
    ("speed_critical_fanout", "Speed-critical fanout"),
    ("u_shaped_diffusion", "U-shaped diffusion"),
];

/// A check's key in words, as its line names it: "Tap distance"
/// (`_title`), its underscores spaces, capitalized (`capitalize`); refused
/// of a key past ASCII, as no key of the catalogue's is (protoc's field
/// names are ASCII).
pub fn title(check: &str) -> Result<String, String> {
    if let Some((_, words)) = TITLES.iter().find(|(key, _)| *key == check) {
        return Ok((*words).to_string());
    }
    if !check.is_ascii() {
        return Err(format!(
            "{} isn't ASCII, whose capitalization the table doesn't write",
            repr(check)
        ));
    }
    capitalize(&check.replace('_', " "))
}

/// `text` as Python's `str.capitalize` writes ASCII: its first character
/// upper-cased and the rest lower-cased, "For manufacturing yield (the drc
/// package's reading)"; refused of words past ASCII, whose case Python's
/// Unicode decides.
pub fn capitalize(text: &str) -> Result<String, String> {
    if !text.is_ascii() {
        return Err(format!(
            "{} isn't ASCII, whose capitalization the table doesn't write",
            repr(text)
        ));
    }
    let mut chars = text.chars();
    Ok(match chars.next() {
        Some(first) => first
            .to_ascii_uppercase()
            .to_string()
            .chars()
            .chain(chars.map(|c| c.to_ascii_lowercase()))
            .collect(),
        None => String::new(),
    })
}

/// A guideline's purpose's name in words, "manufacturing yield", as
/// Python's `GuidelinePurpose.Name(...).replace("_", " ")` writes it.
pub fn purpose_name(purpose: GuidelinePurpose) -> &'static str {
    match purpose {
        GuidelinePurpose::purpose_unspecified => "purpose unspecified",
        GuidelinePurpose::manufacturing_yield => "manufacturing yield",
        GuidelinePurpose::matching_variation => "matching variation",
        GuidelinePurpose::electrical_performance => "electrical performance",
        GuidelinePurpose::reliability => "reliability",
        GuidelinePurpose::rf_noise => "rf noise",
        GuidelinePurpose::other_purpose => "other purpose",
    }
}

/// `PurposeSource.package_reading`: the DRC package reads the purpose into
/// the guideline, where the manual's words don't state it.
const PACKAGE_READING: i32 = 2;

/// The purposes of a guideline that its answer gives, each in words, in
/// their names' order, marked as the DRC package's reading where every
/// attribution of it is, rather than the manual's words: "manufacturing
/// yield (the DRC package's reading) and matching variation"
/// (`_purposes`); and each in the structure. Refused of a purpose that the
/// enum doesn't name, as Python's `Name` raises.
pub fn purposes(attributions: &[PurposeAttribution]) -> Result<(String, Vec<Purpose>), String> {
    let mut sources: HashMap<&'static str, Vec<i32>> = HashMap::new();
    for entry in attributions {
        let purpose = entry.purpose.as_known().ok_or_else(|| {
            format!(
                "Enum GuidelinePurpose has no name defined for value {}",
                entry.purpose.to_i32()
            )
        })?;
        let found = sources.entry(purpose_name(purpose)).or_default();
        let source = entry.source.to_i32();
        if !found.contains(&source) {
            found.push(source);
        }
    }
    let mut names: Vec<(&'static str, Vec<i32>)> = sources.into_iter().collect();
    names.sort_by(|a, b| a.0.cmp(b.0));
    let structure: Vec<Purpose> = names
        .iter()
        .map(|(name, found)| Purpose {
            words: (*name).to_string(),
            package_reading: found.as_slice() == [PACKAGE_READING],
            ..Purpose::default()
        })
        .collect();
    Ok((purpose_words(&structure), structure))
}

/// The words of a guideline's purposes, of their structure: each its name,
/// "(the DRC package's reading)" after one that only the package reads,
/// joined (`_purposes`).
pub fn purpose_words(purposes: &[Purpose]) -> String {
    let words: Vec<String> = purposes
        .iter()
        .map(|purpose| {
            if purpose.package_reading {
                format!("{} (the DRC package's reading)", purpose.words)
            } else {
                purpose.words.clone()
            }
        })
        .collect();
    and(&words)
}
