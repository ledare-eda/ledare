// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The texts of the lowering's failures, as the Python's caller of the
//! lowering wrote them (proposals/done/layout_in_rust.md, step 6e): of each
//! failure that a request's result holds (the crate `failures`), what
//! `str(messages.error_of_message(m))` writes (`text`), and what a stick
//! diagram's or a script's drawing writes of it in its own names
//! (diagram.py's `located`, `located`): each name of the diagram's in its
//! records by its place, `name (mirror_bank.stk:12:9)`, and after its text
//! each of those places, as the front end renders a diagnostic.
//!
//! Ported from failures.py (`held`, the leads, what a proof lacks,
//! `unproven`, `work_limit`, `left_open`, `Undetermined`, `Unfound`),
//! metric.py (`Conflict.describe`, `ConstraintError`, `Room.describe`,
//! `Unanchored`, `BoxDependent`), results.py (`Unproven`) and diagram.py
//! (`located`, `_room_words` and their helpers), in their words.
//!
//! A conflict between native rows says the room between them that its
//! constraints need, which the Python's caller found by a request of its
//! own (lowered.py's `room_of`), the drawing program's (`Asked`): after the
//! rest of its text, as `ConstraintError.__str__` says it, the room as the
//! diagram's gap statements say it (`room_words`) or as it says itself
//! (`room_describe`), why it couldn't be found, or, where finding it met a
//! work limit, the limit's words in place of all.

use conflicts::{Conflict, Held, Row, SiteConflict, option_number, point_of};
use expansion_rust_proto::ledare::stick::{Expanded, Origin};
use failures::{
    By, ConstraintFailure, Corner, CornerKind, Failure, ItemKind, Lacking, Lead, OpenChoices,
    OpenPair, OrderKinds, Unfilled, Unproven,
};
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{Segment, SpatialOrder, node, segment};
use ledare_literals::quoted;
use num_bigint::{BigInt, Sign};
use placement_rust_proto::ledare::rows::{Declarations, DeclaredRow, StatedGap, declared_row};
use python_format::{format_fixed, format_g, format_general, is_space, splitlines};
use results::{Room, Undetermined};
use std::collections::{HashMap, HashSet};
use work::{Call, Limit, Limited, Pass, Spent};

#[cfg(test)]
#[path = "failure_words_tests.rs"]
mod tests;

#[path = "drawing_parts.rs"]
pub mod drawing_parts;

use drawing_parts::{DrawingParts, Frame, Item, Kind as PartKind};

/// What names one of a failure's names, where a client names it: the name
/// itself where none does.
pub type Locate<'a> = Option<&'a dyn Fn(&str) -> String>;

/// What cites the diagram's statement of a pinned gap provenance key
/// (`conflicts::row_gap_key`), e.g. `by exact_gap(a, b, 5000) (f.stk:10:5)`
/// or `at other.stk:10`, where a client has the rows' declarations.
type CiteGap<'a> = Option<&'a dyn Fn(&str) -> Option<String>>;

fn located_name(locate: Locate<'_>, name: &str) -> String {
    locate.map_or_else(|| name.to_string(), |locate| locate(name))
}

// ---------------------------------------------------------------------
// Numbers, as the Python wrote them.

/// `n / d`, of an int of any size, as Python divides two ints: the float
/// nearest the exact quotient, ties to the even; None past a float's range,
/// where Python raises OverflowError.
pub fn true_divide_big(n: &BigInt, d: u64) -> Option<f64> {
    if let Ok(small) = i128::try_from(n) {
        return Some(python_format::true_divide_wide(small, i128::from(d)));
    }
    let negative = n.sign() == Sign::Minus;
    let a = n.magnitude().clone();
    let b = num_bigint::BigUint::from(d);
    // A quotient of 55 or 56 bits, and whether anything is left over.
    let shift = i64::try_from(a.bits()).ok()? - i64::try_from(b.bits()).ok()? - 55;
    let (quotient, rest) = if shift >= 0 {
        let divisor = &b << usize::try_from(shift).ok()?;
        (&a / &divisor, &a % &divisor)
    } else {
        let numerator = &a << usize::try_from(-shift).ok()?;
        (&numerator / &b, &numerator % &b)
    };
    let sticky = rest != num_bigint::BigUint::from(0u8);
    let extra = quotient.bits() - 53;
    let mut mantissa: u64 = u64::try_from(&quotient >> extra).ok()?;
    let mask = (num_bigint::BigUint::from(1u8) << extra) - 1u8;
    let low = &quotient & &mask;
    let half = num_bigint::BigUint::from(1u8) << (extra - 1);
    let mut exponent = shift + i64::try_from(extra).ok()?;
    if low > half || (low == half && (sticky || mantissa & 1 == 1)) {
        mantissa += 1;
        if mantissa == 1 << 53 {
            mantissa >>= 1;
            exponent += 1;
        }
    }
    // mantissa × 2^exponent, of 53 bits: past 2^1024, no float.
    if exponent + 53 > 1024 {
        return None;
    }
    let value = mantissa as f64 * 2f64.powi(i32::try_from(exponent).ok()?);
    Some(if negative { -value } else { value })
}

/// `nm` in um, as failures.py's `um` says a length: `f"{nm / 1000:g}"`.
pub fn um(nm: i64) -> String {
    format_g(python_format::true_divide(nm, 1000))
}

/// `nm` in um, as metric.py's `_um` writes a conflict's lengths: to three
/// places, its zeros after the point and the point itself dropped, "0" of
/// none. A length past a float's range, which a conflict's text never holds
/// (`Conflict::unwritable`), as Python's OverflowError's words.
pub fn um_big(nm: &BigInt) -> String {
    let Some(value) = true_divide_big(nm, 1000) else {
        return "integer division result too large for a float".to_string();
    };
    let text = format_fixed(value, 3);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// `numeral`, a decimal as Python writes a float, written without an
/// exponent and without zeros past its last figure (failures.py's
/// `_positional`): its figures moved, never computed again; a numeral of
/// no figures (inf, nan) as it is.
pub fn positional(numeral: &str) -> String {
    let (mantissa, power) = numeral.split_once('e').unwrap_or((numeral, ""));
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let unsigned = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let figures = format!("{whole}{fraction}");
    if figures.is_empty() || !figures.chars().all(|c| c.is_ascii_digit()) {
        return numeral.to_string();
    }
    let power: i64 = if power.is_empty() {
        0
    } else {
        match power.parse() {
            Ok(power) => power,
            Err(_) => return numeral.to_string(),
        }
    };
    let mut figures = figures;
    let mut point = whole.len() as i64 + power;
    if point < 1 {
        figures = format!("{}{figures}", "0".repeat((1 - point) as usize));
        point = 1;
    }
    let point = point as usize;
    if figures.len() < point {
        figures.push_str(&"0".repeat(point - figures.len()));
    }
    let (whole, fraction) = figures.split_at(point);
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

/// `units` as the shortest decimal that reads back as it, without an
/// exponent (failures.py's `exact`).
pub fn exact(units: f64) -> String {
    positional(&ledare_literals::float(units))
}

/// `units` to four significant digits, without an exponent (failures.py's
/// `rounded`).
pub fn rounded(units: f64) -> String {
    positional(&format_general(units, 4))
}

/// `n` of what `one` calls one, and `more` more or none: an int of i128,
/// which a sum of i64 counts, one for each of fewer than 2^64 records,
/// never passes, as Python's ints never overflow.
fn counted(n: impl Into<i128>, one: &str, more: &str) -> String {
    let n: i128 = n.into();
    let word = if n == 1 { one } else { more };
    format!("{n} {word}")
}

/// `said` joined by commas, and `last` before the last.
fn listed(said: &[String], last: &str) -> String {
    match said {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., final_] => format!("{} {last} {final_}", rest.join(", ")),
    }
}

// ---------------------------------------------------------------------
// A conflict (metric.py's `Conflict.describe`).

/// The prefix of a choice's binaries and of other binaries.
const CHOICE: &str = "$choice.";
const BINARY: &str = "$binary.";

fn binary(name: &str) -> bool {
    name.starts_with(CHOICE) || name.starts_with(BINARY)
}

/// What a conflict leads with (failures.py's `LEADS`).
pub fn lead_words(lead: Lead) -> &'static str {
    match lead {
        Lead::Conflict => "contradictory geometry constraints",
        Lead::Rows => {
            "contradictory geometry constraints, whatever the gaps between the rows, every row's \
             order and x kept"
        }
        Lead::Frames => {
            "contradictory geometry constraints, whatever the gaps between the rows and the \
             frames, every row's order and x within its frame kept"
        }
    }
}

/// The number of the option of a choice's binary `name`, from 1, as a
/// report numbers it (metric.py's `_option`).
fn option(name: &str) -> String {
    option_number(name)
        .and_then(|digits| digits.parse::<BigInt>().ok())
        .map(|number| (number + BigInt::from(1)).to_string())
        .unwrap_or_default()
}

/// `a + b - 2 c`; 0 for no terms (metric.py's `_expression`).
fn expression(terms: &[(String, i64)]) -> String {
    let mut words = String::new();
    for (at, (name, k)) in terms.iter().enumerate() {
        let sign = if at == 0 {
            if *k < 0 { "-" } else { "" }
        } else if *k < 0 {
            " - "
        } else {
            " + "
        };
        let factor = if k.unsigned_abs() == 1 {
            String::new()
        } else {
            format!("{} ", k.unsigned_abs())
        };
        words.push_str(&format!("{sign}{factor}{name}"));
    }
    if words.is_empty() {
        "0".to_string()
    } else {
        words
    }
}

/// A row's terms and its bounds, as `_relation` reads them, the bounds of
/// any size (a choice's option's side subtracts from its lower).
struct Side<'r> {
    terms: Vec<(String, i64)>,
    lower: BigInt,
    upper: Option<BigInt>,
    unit: &'r str,
}

fn side_of(row: &Row) -> Side<'_> {
    Side {
        terms: row.terms.clone(),
        lower: BigInt::from(row.lower),
        upper: row.upper.map(BigInt::from),
        unit: &row.unit,
    }
}

/// `row` with both of its bounds, each binary a term (metric.py's
/// `_whole_row`).
fn whole_row(row: &Side<'_>, grid: i64) -> String {
    let lengths = row.unit.is_empty() && !row.terms.iter().all(|(name, _)| binary(name));
    let mut words = String::new();
    for (at, (name, k)) in row.terms.iter().enumerate() {
        let sign = if at == 0 {
            if *k < 0 { "-" } else { "" }
        } else if *k < 0 {
            " - "
        } else {
            " + "
        };
        let factor = if lengths && binary(name) {
            format!("{} um ", um_big(&(BigInt::from(k.unsigned_abs()) * grid)))
        } else if k.unsigned_abs() == 1 {
            String::new()
        } else {
            format!("{} ", k.unsigned_abs())
        };
        words.push_str(&format!("{sign}{factor}{name}"));
    }
    let expression = if words.is_empty() {
        "0".to_string()
    } else {
        words
    };
    let unit = if row.unit.is_empty() {
        String::new()
    } else {
        format!(" ({})", row.unit)
    };
    let bound = |value: &BigInt| {
        if lengths {
            format!("{} um", um_big(&(value * grid)))
        } else {
            value.to_string()
        }
    };
    match &row.upper {
        None => format!("{expression} >= {}{unit}", bound(&row.lower)),
        Some(upper) if *upper == row.lower => {
            format!("{expression} = {}{unit}", bound(&row.lower))
        }
        Some(upper) => format!(
            "{} <= {expression} <= {}{unit}",
            bound(&row.lower),
            bound(upper)
        ),
    }
}

/// What `row` states, on the side that `factor`'s sign takes, or on both
/// where it is 0, in um (metric.py's `_relation`).
fn relation(row: &Side<'_>, factor: &BigInt, grid: i64) -> String {
    let chosen: Vec<&(String, i64)> = row
        .terms
        .iter()
        .filter(|(name, _)| name.starts_with(CHOICE))
        .collect();
    if !chosen.is_empty() && chosen.len() == row.terms.len() {
        let (first, last) = (option(&chosen[0].0), option(&chosen[chosen.len() - 1].0));
        return format!("one of its options {first} to {last} holds");
    }
    if let [(name, k)] = chosen[..] {
        let side = Side {
            terms: row
                .terms
                .iter()
                .filter(|(name, _)| !name.starts_with(CHOICE))
                .cloned()
                .collect(),
            lower: &row.lower - k,
            upper: None,
            // A row of the side's terms alone, as `Row(rest, ...)` makes
            // it: of no unit, whatever the option's row's.
            unit: "",
        };
        let one = BigInt::from(1);
        let factor = if *factor > one { factor.clone() } else { one };
        return format!(
            "{} (option {})",
            relation(&side, &factor, grid),
            option(name)
        );
    }
    if !row.unit.is_empty() || row.terms.iter().any(|(name, _)| binary(name)) {
        return whole_row(row, grid);
    }
    let zero = BigInt::from(0);
    let equal = row.upper.as_ref().is_some_and(|upper| *upper == row.lower);
    if *factor == zero
        && let Some(upper) = &row.upper
        && !equal
    {
        return format!(
            "{} um <= {} <= {} um",
            um_big(&(&row.lower * grid)),
            expression(&row.terms),
            um_big(&(upper * grid))
        );
    }
    let op = if equal {
        "="
    } else if *factor < zero {
        "<="
    } else {
        ">="
    };
    let bound = match (&row.upper, op) {
        (Some(upper), "<=") => upper,
        _ => &row.lower,
    };
    let flip = |op: &'static str| match op {
        ">=" => "<=",
        "<=" => ">=",
        other => other,
    };
    if let [(name, k)] = &row.terms[..]
        && k.unsigned_abs() == 1
    {
        let op = if *k > 0 { op } else { flip(op) };
        return format!("{name} {op} {} um", um_big(&(bound * *k * grid)));
    }
    if let [first, second] = &row.terms[..] {
        let mut ks = [first.1, second.1];
        ks.sort_unstable();
        if ks == [-1, 1] {
            // Sorted by -k, stably: the term of +1 first.
            let (p, q) = if first.1 == 1 {
                (first, second)
            } else {
                (second, first)
            };
            let c = bound * grid;
            let rest = if c > zero {
                format!(" + {} um", um_big(&c))
            } else if c < zero {
                format!(" - {} um", um_big(&-c))
            } else {
                String::new()
            };
            return format!("{} {op} {}{rest}", p.0, q.0);
        }
    }
    format!(
        "{} {op} {} um",
        expression(&row.terms),
        um_big(&(bound * grid))
    )
}

/// Whether `c` is a character of a name's word (alphanumeric or `_ . + - $`).
fn name_character(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '+' | '-' | '$')
}

/// `reason` with each of `names` that it names, as a whole word, replaced
/// by what `locate` says of it, but a name that a quote opens (metric.py's
/// `_located`): the regular expression's alternatives, the longest first,
/// tried in their order at each place, as Python's `re.sub` tries them. An
/// empty name, the last alternative, matches nothing at each place where
/// the words around it allow, the text's end too, as `re.sub` replaces an
/// empty match; but not again where the last match was empty, where it
/// takes a nonempty one or moves on (sre's `must_advance`).
fn located_reason(reason: &str, names: &[String], locate: Locate<'_>) -> String {
    let Some(locate) = locate else {
        return reason.to_string();
    };
    if names.is_empty() {
        return reason.to_string();
    }
    let mut alternatives: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    alternatives.sort_by(|a, b| {
        b.chars()
            .count()
            .cmp(&a.chars().count())
            .then_with(|| a.cmp(b))
    });
    let empty = alternatives.last() == Some(&"");
    let chars: Vec<(usize, char)> = reason.char_indices().collect();
    let byte_at = |at: usize| chars.get(at).map_or(reason.len(), |&(byte, _)| byte);
    // The match at the place `at`, of the alternative that matches there,
    // and where it ends, in characters.
    let matched = |at: usize, must_advance: bool| -> Option<(usize, &str)> {
        let before = at.checked_sub(1).map(|before| chars[before].1);
        if before.is_some_and(|b| name_character(b) || b == '\'' || b == '"') {
            return None;
        }
        let byte = byte_at(at);
        for alternative in &alternatives {
            if alternative.is_empty() {
                let after = chars.get(at).map(|&(_, c)| c);
                if empty && !must_advance && !after.is_some_and(name_character) {
                    return Some((at, alternative));
                }
                continue;
            }
            if !reason[byte..].starts_with(alternative) {
                continue;
            }
            let end = byte + alternative.len();
            if reason[end..].chars().next().is_some_and(name_character) {
                continue;
            }
            return Some((at + alternative.chars().count(), alternative));
        }
        None
    };
    let mut written = String::with_capacity(reason.len());
    let (mut at, mut must_advance) = (0, false);
    loop {
        let found = (at..=chars.len()).find_map(|place| {
            matched(place, must_advance && place == at).map(|(end, name)| (place, end, name))
        });
        let Some((place, end, name)) = found else {
            written.push_str(&reason[byte_at(at)..]);
            return written;
        };
        written.push_str(&reason[byte_at(at)..byte_at(place)]);
        written.push_str(&locate(name));
        must_advance = end == place;
        at = end;
    }
}

/// The conflict as an error says it, after `lead` (metric.py's
/// `Conflict.describe`).
pub fn describe(conflict: &Conflict, locate: Locate<'_>, lead: &str) -> String {
    describe_kept(conflict, locate, lead, None, None)
}

/// `describe`, of a conflict whose narrowing stopped, with `kept`, the
/// lines that say its rows by the drawing's parts (`kept_lines`), where
/// given: after its head, in place of its first rows, where it has more
/// than it shows; after every row, where it has no more.
fn describe_kept(
    conflict: &Conflict,
    locate: Locate<'_>,
    lead: &str,
    kept: Option<&[String]>,
    cite_gap: CiteGap<'_>,
) -> String {
    let n = conflict.rows.len();
    let one = n == 1;
    let these = if one {
        "this one".to_string()
    } else {
        format!("these {n}")
    };
    let hold = if one { "can't hold" } else { "can't all hold" };
    let head = if !conflict.stopped.is_empty() {
        format!(
            "{} while narrowing them down: {these} of its {} {hold}, but not all of them may be \
             needed",
            conflict.stopped, conflict.of
        )
    } else if conflict.chooses
        && conflict
            .rows
            .iter()
            .any(|row| row.terms.iter().any(|(name, _)| name.starts_with(CHOICE)))
    {
        format!("{these} {hold}, whichever of its options each choice among them takes")
    } else if conflict.chooses {
        format!("{these} {hold}, with each binary among them 0 or 1")
    } else if conflict.off_grid {
        format!(
            "{these} {hold} on the {} nm grid, though {} could off it",
            conflict.grid,
            if one { "it" } else { "they" }
        )
    } else if let Some(factors) = &conflict.factors {
        let adds = if one { "it needs" } else { "they add up to" };
        let mut head = format!(
            "{these} {hold}, as {adds} 0 >= {} um",
            um_big(&(conflict.excess() * conflict.grid))
        );
        let unit = BigInt::from(1);
        if factors.iter().any(|f| f.magnitude() != unit.magnitude()) {
            head.push_str(", each taken as many times as its number");
        }
        head
    } else {
        format!("{these} {hold}")
    };
    let kept = kept.filter(|_| !conflict.stopped.is_empty());
    let shown = conflict.shown();
    let sites = conflict
        .sites
        .as_ref()
        .map(|sites| site_lines(sites, locate, cite_gap))
        .unwrap_or_default();
    if let Some(kept) = kept
        && n > shown
    {
        let mut lines = vec![format!("{lead}: {head}.")];
        lines.extend(kept.iter().cloned());
        lines.extend(sites);
        return lines.join("\n");
    }
    let mut lines = vec![format!("{lead}: {head}:")];
    let zeros = vec![BigInt::from(0); n];
    let factors = conflict.factors.as_ref().unwrap_or(&zeros);
    let unit = BigInt::from(1);
    let scaled = factors.iter().any(|f| f.magnitude() > unit.magnitude());
    for (row, factor) in conflict.rows.iter().zip(factors).take(shown) {
        let times = if scaled {
            format!("{} x ", factor.magnitude())
        } else {
            String::new()
        };
        let mut reason = located_reason(&row.reason, &row.names, locate);
        if let Some(cite_gap) = cite_gap
            && let Some(key) = conflicts::row_gap_key(row)
            && let Some(cited) = cite_gap(key)
        {
            if reason.ends_with(", pinned") {
                reason = format!("{reason} {cited}");
            } else {
                reason = format!("{reason}, pinned {cited}");
            }
        }
        lines.push(format!(
            "  {times}{reason}: {}",
            relation(&side_of(row), factor, conflict.grid)
        ));
    }
    if n > shown {
        lines.push(format!("  and {} more", n - shown));
    }
    lines.extend(kept.into_iter().flatten().cloned());
    lines.extend(sites);
    lines.join("\n")
}

/// What a conflict's text says of the construction sites that it
/// implicates, after its rows (metric.py's `SiteConflict.lines`;
/// proposals/done/lowering_construction_choices.md, §4): of one site whose
/// alternatives the lowering tried alone, each alternative and why it
/// fails, ruled out before the solve or by its own conflict's rows, said
/// as a conflict is; else the sites whose alternatives its rows rule out
/// together.
fn site_lines(sites: &SiteConflict, locate: Locate<'_>, cite_gap: CiteGap<'_>) -> Vec<String> {
    if sites.alternatives.is_empty() {
        let which = if sites.sites.len() == 1 {
            "site"
        } else {
            "sites"
        };
        return vec![format!(
            "They rule out the alternatives of {which} {} together.",
            listed(&sites.sites, "and")
        )];
    }
    let mut lines = vec![format!(
        "Site {} can't take any of its alternatives alone:",
        sites.site
    )];
    for a in &sites.alternatives {
        match &a.conflict {
            None => lines.push(format!(
                "  {}: ruled out before the solve: {}",
                a.alternative, a.excluded
            )),
            Some(conflict) => lines.push(format!(
                "  {}: {}",
                a.alternative,
                describe_kept(conflict, locate, "its constraints", None, cite_gap)
                    .replace('\n', "\n  ")
            )),
        }
    }
    lines
}

/// The most items that a stopped conflict's words list by the rows that
/// they hold, where its narrowing didn't find each needed.
pub const MOST_ITEMS: usize = 12;

/// A stopped conflict's rows by the drawing's parts (drawing_parts.rs),
/// where its narrowing narrowed by them (`Conflict.parts`), which its words
/// say in place of its first rows (`kept_words`), so that a narrowing that
/// its limits stopped still says what the contradiction is between: the
/// frames that the narrowing kept, by their places in `parts.frames`, with
/// how many of its rows each holds, and whether each is needed with the
/// others, where the drawing has frames and the narrowing reached them;
/// where the narrowing's items' level ended, the items that it kept, each
/// needed with the others, else the items that most of its rows are of, as
/// many as `MOST_ITEMS`, each by its place in `parts.items` and how many
/// rows it holds, the most first, those of as many in the drawing's order;
/// how many items in all its rows are of; and how many rows are of no item.
/// A row is counted in each part that it is of, as the narrowing drops it
/// with each (`Members::of_row`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Tally {
    frames: Vec<(usize, usize)>,
    frames_needed: bool,
    items: Vec<(usize, usize)>,
    items_needed: bool,
    total: usize,
    unparted: usize,
}

impl Tally {
    /// Of `conflict`, by `parts`; none where the narrowing narrowed by no
    /// part, or the drawing has no item.
    fn of(conflict: &Conflict, parts: &DrawingParts) -> Option<Tally> {
        if parts.items.is_empty() {
            return None;
        }
        let given = parts.parts();
        let members = given.members();
        let items_level = given.levels.len() - 1;
        let count = |level: usize, of: usize| -> Vec<usize> {
            let mut counts = vec![0; of];
            for row in &conflict.rows {
                for p in members[level].of_row(row) {
                    counts[p] += 1;
                }
            }
            counts
        };
        let mut tally = Tally::default();
        if parts.framed() {
            // The frames that the narrowing kept, where it reached their
            // level; else, as where the budget ran out before it began, every
            // frame that a row is of, none shown needed.
            let found = conflict.parts.first();
            let counts = count(0, parts.frames.len());
            tally.frames = (0..parts.frames.len())
                .filter(|&f| {
                    counts[f] > 0 && found.is_none_or(|k| k.kept.contains(&parts.frames[f].key()))
                })
                .map(|f| (f, counts[f]))
                .collect();
            tally.frames_needed = found.is_some_and(|k| k.needed);
        }
        let counts = count(items_level, parts.items.len());
        let mut order: Vec<usize> = (0..parts.items.len()).filter(|&i| counts[i] > 0).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
        tally.total = order.len();
        // The items' level ended where the narrowing reached as many levels
        // as the drawing has and the last's solves all ended.
        let found = conflict
            .parts
            .get(items_level)
            .filter(|found| conflict.parts.len() == given.levels.len() && found.needed);
        tally.items_needed = found.is_some();
        tally.items = match found {
            Some(found) => order
                .into_iter()
                .filter(|&i| found.kept.contains(&parts.items[i].key()))
                .map(|i| (i, counts[i]))
                .collect(),
            None => order
                .into_iter()
                .take(MOST_ITEMS)
                .map(|i| (i, counts[i]))
                .collect(),
        };
        tally.unparted = conflict
            .rows
            .iter()
            .filter(|row| members[items_level].of_row(row).is_empty())
            .count();
        Some(tally)
    }
}

/// `tally` in words, of the `writer`'s frames and items, which `frame` and
/// `item` name: the lines that a stopped conflict's words say after its
/// head (`describe_kept`).
fn kept_words(
    tally: &Tally,
    parts: &DrawingParts,
    writer: &str,
    frame: &dyn Fn(&Frame) -> String,
    item: &dyn Fn(&Item) -> String,
    gap_total: usize,
    shown_gaps: &[String],
) -> Vec<String> {
    let rows = |n: usize| counted(n as i64, "row", "rows");
    // Each needed with the others of `n`, as a narrowing's level found it.
    let each = |n: usize| match n {
        1 => "which is needed: without it, the rest of the rows hold",
        2 => "each needed with the other: without either, the rest of the rows hold",
        _ => "each needed with the others: without any one of them, the rest of the rows hold",
    };
    let mut lines = Vec::new();
    if !tally.frames.is_empty() {
        let said: Vec<String> = tally
            .frames
            .iter()
            .map(|&(f, n)| format!("{} ({})", frame(&parts.frames[f]), rows(n)))
            .collect();
        let needed = if tally.frames_needed {
            format!(", {}", each(said.len()))
        } else {
            String::new()
        };
        lines.push(format!(
            "They are of the {writer}'s {} {}{needed}.",
            if said.len() == 1 { "frame" } else { "frames" },
            listed(&said, "and")
        ));
    }
    if !tally.items.is_empty() {
        let n = tally.items.len();
        lines.push(if tally.items_needed {
            format!(
                "Its narrowing found the {} that they are of, {}. By their rows, the most first:",
                if n == 1 {
                    format!("{writer}'s item")
                } else {
                    format!("{n} items of the {writer}")
                },
                each(n)
            )
        } else {
            format!(
                "By the {} of the {writer} that they are of, the most rows first{}:",
                counted(tally.total as i64, "item", "items"),
                if tally.total > n {
                    format!(", {n} of them")
                } else {
                    String::new()
                }
            )
        });
        for &(i, count) in &tally.items {
            lines.push(format!("  {}: {}", item(&parts.items[i]), rows(count)));
        }
        if !tally.items_needed && tally.total > n {
            lines.push(format!(
                "  and {}",
                counted((tally.total - n) as i64, "more item", "more items")
            ));
        }
    }
    if tally.unparted > 0 {
        lines.push(format!(
            "And {} of no item of the {writer}'s, as the rows' and the frames' offsets.",
            rows(tally.unparted)
        ));
    }
    if gap_total > 0 && !shown_gaps.is_empty() {
        let cap = if gap_total > shown_gaps.len() {
            format!(", {} of them", shown_gaps.len())
        } else {
            String::new()
        };
        let maybe = if gap_total == 1 {
            "it may not be needed"
        } else {
            "not all of them may be needed"
        };
        lines.push(format!(
            "Among them, {} ({maybe}{cap}): {}.",
            counted(
                gap_total as i64,
                "pinned gap statement",
                "pinned gap statements"
            ),
            shown_gaps.join(", "),
        ));
    }
    lines
}

// ---------------------------------------------------------------------
// What a proof lacks (failures.py's `Corner`, `Unfilled`, `Unseparated`).

const AFTER: &str =
    "add a spatial order between the relevant segments, junctions or placed objects";

fn layers(lacking: &Lacking) -> Vec<&str> {
    match lacking {
        Lacking::Corner(Corner { layer, .. }) | Lacking::Unfilled(Unfilled { layer, .. }) => {
            vec![layer]
        }
        Lacking::Unseparated(u) if u.first_layer == u.second_layer => vec![&u.first_layer],
        Lacking::Unseparated(u) => vec![&u.first_layer, &u.second_layer],
    }
}

/// What the proof lacks of the two, before what it asks (`said`), its two
/// owners `first` and `second` as named.
fn said(lacking: &Lacking, first: &str, second: &str) -> String {
    match lacking {
        Lacking::Corner(c) => {
            let rule = match c.kind {
                CornerKind::Width => "least width",
                CornerKind::Space => "space",
            };
            let kind = match c.kind {
                CornerKind::Width => "width",
                CornerKind::Space => "space",
            };
            format!(
                "{first} ({0}, {1}) and {second} ({0}, {1}): the net's metal meets itself corner \
                 to corner there {2} um apart, under {0}'s {rule} of {3} um, which DRC finds as a \
                 {kind}",
                c.layer,
                c.net,
                um(c.distance),
                um(c.figure)
            )
        }
        Lacking::Unfilled(u) => {
            let mut whys: Vec<String> = Vec::new();
            if u.fill {
                whys.push(
                    "one of them is a fill, which isn't filled against other shapes in turn"
                        .to_string(),
                );
            }
            if let Some(across) = u.across {
                whys.push(format!(
                    "their common extent across it, {} um, is under {}'s least width, {} um, \
                     which a fill would be",
                    um(across),
                    u.layer,
                    um(u.least)
                ));
            }
            let why = if whys.is_empty() {
                "no fill closes it".to_string()
            } else {
                whys.join(" and ")
            };
            format!(
                "{first} ({0}, {1}) and {second} ({0}, {2}), which the proof takes as one \
                 conductor, face each other {3} um apart, under {0}'s space of {4} um, and nothing \
                 fills the gap between them: {why}",
                u.layer,
                u.first_net,
                u.second_net,
                um(u.gap),
                um(u.space)
            )
        }
        Lacking::Unseparated(u) => {
            let mut by = match u.by {
                By::None => String::new(),
                By::TopPlate => {
                    " from a MIM top plate (or proven enclosure of the whole plate)".to_string()
                }
                By::BottomPlate => format!(
                    " of {} um from a MIM capacitor's bottom plate {}",
                    um(u.gap),
                    if u.statement.is_empty() {
                        "on another net"
                    } else {
                        &u.statement
                    }
                ),
                By::Spacing => format!(" of {} um, by {}", um(u.gap), u.statement),
                By::Array => format!(" of {} um, as cuts of an array", um(u.gap)),
            };
            if u.one_net {
                by.push_str(&format!(
                    ", as shapes of one net that the routing doesn't join on {}",
                    u.first_layer
                ));
            }
            format!(
                "{first} ({}, {}) and {second} ({}, {}) lack a proven separation{by}",
                u.first_layer, u.first_net, u.second_layer, u.second_net
            )
        }
    }
}

fn owners(lacking: &Lacking) -> (&str, &str) {
    match lacking {
        Lacking::Corner(c) => (&c.first, &c.second),
        Lacking::Unfilled(u) => (&u.first, &u.second),
        Lacking::Unseparated(u) => (&u.first, &u.second),
    }
}

/// `str(lacking)`, its owners as named.
fn lacking_text(lacking: &Lacking, first: &str, second: &str) -> String {
    let said = said(lacking, first, second);
    match lacking {
        Lacking::Unseparated(_) => {
            format!("{said}; {AFTER}, or change the explicit path. No detour was chosen.")
        }
        _ => format!(
            "{said}; {AFTER} that keeps them apart, or change the explicit path. No detour was \
             chosen."
        ),
    }
}

/// `order` as a relation of its items, each before the next, on its layers
/// where it names them (failures.py's `_relation`).
fn order_relation(order: &SpatialOrder, locate: Locate<'_>) -> String {
    let word = match order.direction.as_known() {
        Some(Direction::LEFT_TO_RIGHT) => "left of",
        Some(Direction::BOTTOM_TO_TOP) => "below",
        Some(Direction::TOP_TO_BOTTOM) => "above",
        _ => "",
    };
    let items: Vec<String> = order
        .items
        .iter()
        .map(|item| located_name(locate, item))
        .collect();
    let said = if order.meets {
        let axis = if word == "left of" { "x" } else { "y" };
        format!("{} sharing a width along {axis}", items.join(" and "))
    } else {
        items.join(&format!(" {word} "))
    };
    if order.layers.is_empty() {
        said
    } else {
        format!("{said} on {}", order.layers.join(", "))
    }
}

/// What an Unproven error says (failures.py's `unproven`).
fn unproven(error: &Unproven, locate: Locate<'_>, cite_gap: CiteGap<'_>) -> String {
    let more = if error.others != 0 {
        format!(
            " ({} more {} one too)",
            error.others,
            if error.others == 1 {
                "pair lacks"
            } else {
                "pairs lack"
            }
        )
    } else {
        String::new()
    };
    let (first, second) = owners(&error.lacking);
    let (first, second) = (located_name(locate, first), located_name(locate, second));
    let Some(ruled_out) = &error.ruled_out else {
        return format!("{}{more}", lacking_text(&error.lacking, &first, &second));
    };
    let lacked = layers(&error.lacking);
    let settles = |order: &SpatialOrder| {
        if lacked.len() == 1 {
            order.layers.len() == 1 && order.layers[0] == lacked[0]
        } else {
            order.layers.is_empty()
        }
    };
    let settled = ruled_out
        .relations
        .iter()
        .all(|ruled| settles(&ruled.order));
    let (head, after) = if settled {
        (
            "no order can keep them apart: every relation contradicts the differences".to_string(),
            "Change the constraints above, or the routing.".to_string(),
        )
    } else {
        let alone = if lacked.len() == 1 {
            format!("on {} alone", lacked[0])
        } else {
            "on every layer".to_string()
        };
        (
            "no relation keeps them apart on all the layers that it names together: each \
             contradicts the differences there"
                .to_string(),
            format!(
                "An order of them {alone} isn't ruled out: state one, or change the constraints \
                 above, or the routing."
            ),
        )
    };
    let mut lines = vec![format!(
        "{}; {head}:",
        said(&error.lacking, &first, &second)
    )];
    for ruled in &ruled_out.relations {
        let described = describe_kept(
            &ruled.conflict,
            locate,
            &order_relation(&ruled.order, locate),
            None,
            cite_gap,
        );
        lines.extend(
            splitlines(&described)
                .into_iter()
                .map(|line| format!("  {line}")),
        );
    }
    lines.push(format!("{after} No detour was chosen.{more}"));
    lines.join("\n")
}

// ---------------------------------------------------------------------
// A work limit (failures.py's `work_limit` and `left_open`).

fn whose(pass: Pass) -> &'static str {
    match pass {
        Pass::SingleCut => "the single-cut pass's",
        Pass::Decide => "the decide pass's",
        Pass::Draw => "the draw pass's",
        Pass::Room => "the room's",
    }
}

fn calls(call: Call) -> (&'static str, &'static str) {
    match call {
        Call::Solve => ("solve", "solves"),
        Call::Minimum => ("clearance query", "clearance queries"),
        Call::Anchored => (
            "check of a point within half the box",
            "checks of a point within half the box",
        ),
        Call::Narrow => ("narrowing of a conflict", "narrowings of a conflict"),
    }
}

fn kinds(kind: ItemKind) -> (&'static str, &'static str) {
    match kind {
        ItemKind::Pin => ("a pin", "two pins"),
        ItemKind::Junction => ("a junction", "two junctions"),
        ItemKind::Via => ("a via", "two vias"),
        ItemKind::Boundary => ("a boundary", "two boundaries"),
        ItemKind::Segment => ("a segment", "two segments"),
        ItemKind::Bound => ("a row's bound", "two rows' bounds"),
        ItemKind::Rail => ("a row's rail", "two rows' rails"),
        ItemKind::Metal => ("a row's metal", "two rows' metals"),
        ItemKind::Support => ("a contact's support", "two contacts' supports"),
        ItemKind::Object => ("a placed object", "two placed objects"),
    }
}

fn between(group: &OrderKinds) -> String {
    if group.first == group.second {
        format!("between {}", kinds(group.first).1)
    } else {
        format!(
            "between {} and {}",
            kinds(group.first).0,
            kinds(group.second).0
        )
    }
}

/// How many pairs' orders a pass left open.
fn open_orders(open: &OpenChoices) -> i128 {
    open.order_kinds
        .iter()
        .map(|group| i128::from(group.pairs))
        .sum()
}

/// What to state to shrink a metric solve that stopped at its limit or its
/// budget, of a pass that left `open` (failures.py's `shrinks`), in the order
/// that the words advise them: the cuts of vias and the gaps as a drawing
/// chose them, and subcells for a large layout; an order between two items,
/// where an order or a pad's side is open, last. The single-cut pass models
/// every via with room for one cut, frees every gap, stated or not, and
/// opens no choice among ambiguous orders (`dry`), so that it has no cut,
/// gap or ambiguous order to pin: subcells are all that it is advised.
fn shrinks(pass: Pass, open: &OpenChoices) -> String {
    let subcells = "draw a large layout as subcells".to_string();
    if matches!(pass, Pass::SingleCut) {
        return format!("to shrink the solve, {subcells}");
    }
    let mut ways: Vec<String> = Vec::new();
    let mut chosen: Vec<String> = Vec::new();
    if !open.rooms.is_empty() {
        chosen.push("each via's cuts".to_string());
    }
    if open.row_gaps != 0 {
        chosen.push("each gap between rows".to_string());
    }
    if open.frame_gaps != 0 {
        chosen.push("each gap between frames".to_string());
    }
    if !chosen.is_empty() {
        ways.push(format!(
            "state {} as a drawing that finished chose them",
            listed(&chosen, "and")
        ));
    }
    ways.push(subcells);
    if open_orders(open) != 0 || open.pad_sides != 0 {
        ways.push("state an order between two items".to_string());
    }
    format!("to shrink the solve, {}", listed(&ways, "or"))
}

/// What a pass left its solve to choose, counted (failures.py's
/// `left_open`).
pub fn left_open(open: &OpenChoices) -> String {
    let mut said: Vec<String> = Vec::new();
    let mut groups: Vec<&OrderKinds> = open.order_kinds.iter().collect();
    groups.sort_by_key(|group| std::cmp::Reverse(group.pairs));
    let orders: i128 = groups.iter().map(|group| i128::from(group.pairs)).sum();
    if orders != 0 {
        let mut named: Vec<String> = groups
            .iter()
            .take(3)
            .map(|group| format!("{} {}", group.pairs, between(group)))
            .collect();
        let others: i128 = groups
            .iter()
            .skip(3)
            .map(|group| i128::from(group.pairs))
            .sum();
        if others != 0 {
            named.push(format!("{others} between other items"));
        }
        said.push(format!(
            "{} ({})",
            counted(orders, "order choice", "order choices"),
            listed(&named, "and")
        ));
    }
    if !open.rooms.is_empty() {
        let rooms = open.rooms.len() as i64;
        said.push(counted(
            rooms,
            "choice of a via's cuts",
            "choices of vias' cuts",
        ));
    }
    for (n, one, more) in [
        (open.row_gaps, "gap between rows", "gaps between rows"),
        (open.frame_gaps, "gap between frames", "gaps between frames"),
        (
            open.pad_sides,
            "pad's side of a shape",
            "pads' sides of shapes",
        ),
        (
            open.frame_sides,
            "frame clearance choice",
            "frame clearance choices",
        ),
        (
            open.same_metal,
            "place by a matched group's gates",
            "places by matched groups' gates",
        ),
        (
            open.latch_up_steps,
            "latch-up step choice",
            "latch-up step choices",
        ),
        (
            open.site_rects,
            "site rectangle choice",
            "site rectangle choices",
        ),
    ] {
        if n != 0 {
            said.push(counted(n, one, more));
        }
    }
    if said.is_empty() {
        return "the pass left nothing open".to_string();
    }
    format!("the pass left open {}", listed(&said, "and"))
}

/// What a metric solve that met its limit says (failures.py's
/// `work_limit`).
pub fn work_limit(pass: Pass, limited: &Limited, open: Option<&OpenChoices>) -> String {
    let whose = format!("{} metric solve", whose(pass));
    let units = "of CP-SAT's deterministic units";
    let conflicts = matches!(limited.limit, Limit::Conflicts(_));
    let mut said: Vec<String> = Vec::new();
    for (at, spent) in limited.spent.iter().enumerate() {
        let Spent {
            call,
            calls: n,
            units: spent_units,
        } = spent;
        let (one, more) = calls(*call);
        let counted = format!("its {n} {}", if *n == 1 { one } else { more });
        if at == 0 {
            let of = if conflicts { units } else { "of them" };
            said.push(format!("{counted} spent {} {of}", rounded(*spent_units)));
        } else {
            said.push(format!("{counted} {}", rounded(*spent_units)));
        }
    }
    let calls = match said.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let (met, applies) = match limited.limit {
        Limit::Budget(value) => {
            let mut head = format!(
                "{whose} exhausted its total budget of {} {units}",
                exact(value)
            );
            if !calls.is_empty() {
                head = format!("{head}: {calls}");
            }
            return match open {
                None => head,
                Some(open) => format!("{head}; {}; {}", shrinks(pass, open), left_open(open)),
            };
        }
        // CP-SAT applies a conflict limit to each search of a solve, and a
        // level may run several, whose conflicts it reports together
        // (cpsat.cc's `Stopped`): the limit isn't a level's or a query's.
        Limit::Conflicts(value) => (
            format!("its conflict limit, {value} conflicts"),
            "which CP-SAT applies to each search of a solve separately",
        ),
        // A level of a solve and a query have each the whole limit, while
        // what the calls spent is added up over them: the one that stopped
        // ran to the limit, so what it needs to finish isn't known.
        Limit::Work(value) => (
            format!("its work limit, {} {units}", exact(value)),
            "which applies to each level of a solve and to each query separately",
        ),
    };
    let mut head = format!(
        "{whose} of {} reached {met}, {applies}, so that what the one that stopped there \
         would need to finish is unknown",
        limited.what
    );
    if !calls.is_empty() {
        head = format!("{head} (in all, {calls})");
    }
    let advice = match open {
        None => "state some of the lowering's open choices".to_string(),
        Some(open) => format!("{}; {}", shrinks(pass, open), left_open(open)),
    };
    format!("{head}: it proves nothing of the layouts that the routing states; {advice}")
}

// ---------------------------------------------------------------------
// The failures' texts.

/// What a ConstraintError says but its room: its conflict after its lead,
/// or its kind's text, then `notes` (metric.py's `_message`); of a stopped
/// conflict, with `kept`, its rows by the drawing's parts, where given
/// (`describe_kept`).
fn constraint(
    error: &ConstraintFailure,
    locate: Locate<'_>,
    notes: &[String],
    kept: Option<&[String]>,
    cite_gap: CiteGap<'_>,
) -> String {
    let said = match (&error.held, &error.conflict) {
        (Some(held), _) => held_text(*held, &error.reason),
        (None, Some(conflict)) => {
            describe_kept(conflict, locate, lead_words(error.lead), kept, cite_gap)
        }
        (None, None) => String::new(),
    };
    std::iter::once(said)
        .chain(notes.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n")
}

fn held_text(held: Held, reason: &str) -> String {
    held.text(reason)
}

/// `names` as a failure's text lists them: as Python writes a list of
/// them, or, named by `locate`, each as it says, between brackets
/// (metric.py's `_names`).
fn names(listed: &[String], locate: Locate<'_>) -> String {
    match locate {
        None => format!(
            "[{}]",
            listed
                .iter()
                .map(|name| quoted(name))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Some(locate) => format!(
            "[{}]",
            listed
                .iter()
                .map(|name| locate(name))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn unanchored(listed: &[String], locate: Locate<'_>) -> String {
    format!(
        "no lower anchor for {}; add a spatial relation to a terminal or placed object",
        names(listed, locate)
    )
}

fn box_dependent(listed: &[String], locate: Locate<'_>) -> String {
    format!(
        "the values that the metric solve found for {} hold only with other coordinates beyond \
         half its box, which nothing anchors: the box decides them",
        names(listed, locate)
    )
}

/// `str(messages.error_of_message(m))` of the failure that `m` holds: a
/// plain failure's text, its ConstraintError with no room.
pub fn text(failure: &Failure) -> String {
    match failure {
        Failure::Constraint(error) => constraint(error, None, &error.notes, None, None),
        Failure::Unanchored(listed) => unanchored(listed, None),
        Failure::BoxDependent(listed) => box_dependent(listed, None),
        Failure::Unproven(error) => unproven(error, None, None),
        Failure::WorkLimit {
            pass,
            limited,
            open,
        } => work_limit(*pass, limited, open.as_ref()),
        Failure::Refused { text, .. } | Failure::Invalid { text, .. } => text.clone(),
    }
}

// ---------------------------------------------------------------------
// A conflict's room (metric.py's `Room.describe`, `ConstraintError`).

/// A conflict's room, as its error's message found it when it asked for it
/// (metric.py's `ConstraintError.room`): none, which its message doesn't
/// say; the room; why it couldn't be found, `Unfound`'s text (the class
/// and the words of what finding it raised); or the work limit that
/// finding it met, whose words its message says in place of all.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomFound {
    None,
    Found(Box<Room>),
    Unfound(String),
    Limit(Box<Failure>),
}

/// Why a room's solve couldn't determine its gaps (failures.py's
/// `Undetermined.__str__`): what nothing anchors, as Python writes a list
/// of them.
fn undetermined(why: &Undetermined) -> String {
    match &why.names {
        Some(listed) => format!(
            "its solve is unanchored: nothing anchors {}",
            names(listed, None)
        ),
        None => "its least gaps depend on the metric solver's box: at them, some coordinates \
                 stand only beyond half of it, where nothing anchors them"
            .to_string(),
    }
}

/// `said` joined by commas, and " and " before the last, as the room's
/// texts list their gaps; "" of none.
fn and_listed(said: &[String]) -> String {
    match said.split_last() {
        None => String::new(),
        Some((last, rest)) => format!(
            "{}{}{last}",
            rest.join(", "),
            if rest.is_empty() { "" } else { " and " }
        ),
    }
}

/// A gap that a room widens, as it says it: its words, how much it needs
/// and as placed, and whether the layout pins it, where it lets others
/// widen.
fn wider(named: String, least: i64, placed: i64, pinned: bool) -> String {
    format!(
        "{named} {least} nm (placed {placed}{}",
        if pinned { ", pinned)" } else { ")" }
    )
}

/// The room as an error says it (metric.py's `Room.describe`): each gap
/// that it widens, as it needs it and as placed, and every gap as the
/// rows' gaps take it, or, where frames stand side by side, as the frames'
/// gaps and each frame take them (`_framed`); or, where
/// no gaps would do, its conflict, its routing objects named by `locate`;
/// or, where the solve couldn't determine the gaps, why. Its conflict is
/// one that can be written, as a room's decoding refuses another
/// (messages.rs's `room_of_message`, as messages.py's).
pub fn room_describe(room: &Room, locate: Locate<'_>) -> String {
    if let Some(why) = &room.undetermined {
        let where_ = if room.framed {
            "the rows and the frames"
        } else {
            "the rows"
        };
        return format!(
            "The room between {where_} could not be determined because {}. No gaps are \
             recommended.",
            undetermined(why)
        );
    }
    if room.framed {
        return framed(room, locate);
    }
    let head = if room.of.is_empty() {
        "More room between the rows"
    } else {
        room.of.as_str()
    };
    let gaps = room.gaps.as_deref().unwrap_or_default();
    // Where the layout lets some gaps widen, those that it pins say so.
    let pinned = gaps.iter().any(|g| g.free);
    let widened: Vec<String> = gaps
        .iter()
        .filter(|g| g.least > g.placed)
        .map(|g| {
            wider(
                format!("{} to {}", g.upper, g.lower),
                g.least,
                g.placed,
                pinned && !g.free,
            )
        })
        .collect();
    if room.gaps.is_none() {
        return match &room.conflict {
            None => format!("{head} wouldn't let them all hold."),
            Some(conflict) => describe(
                conflict,
                locate,
                &format!(
                    "{head} wouldn't let them all hold: whatever the gaps, every row's order \
                     and x kept"
                ),
            ),
        };
    }
    if widened.is_empty() {
        return format!(
            "{head} may still help, but the room's solve already holds at the gaps as placed, so \
             no least widening was found."
        );
    }
    let stated: Vec<String> = gaps.iter().map(|g| g.least.to_string()).collect();
    format!(
        "{head} would let them all hold, at the least {}: rows' gaps=[{}] nm, \
         top to bottom.",
        and_listed(&widened),
        stated.join(", ")
    )
}

/// `room_describe` where frames stand side by side (`Room._framed`): the
/// gaps between the rows of each frame and between the frames, each as the
/// frames' gaps and each frame take them.
fn framed(room: &Room, locate: Locate<'_>) -> String {
    let gaps = room.gaps.as_deref().unwrap_or_default();
    let rows: Vec<_> = gaps.iter().filter(|g| g.least > g.placed).collect();
    let frames: Vec<_> = room.frames.iter().filter(|g| g.least > g.placed).collect();
    let where_ = match (rows.is_empty(), frames.is_empty()) {
        (false, false) => "the rows and the frames",
        (_, false) => "the frames",
        _ => "the rows",
    };
    let head = if room.of.is_empty() {
        format!("More room between {where_}")
    } else {
        room.of.clone()
    };
    let pinned = gaps.iter().any(|g| g.free) || room.frames.iter().any(|g| g.free);
    let widened: Vec<String> = rows
        .iter()
        .map(|g| {
            wider(
                format!("{} to {}", g.upper, g.lower),
                g.least,
                g.placed,
                pinned && !g.free,
            )
        })
        .chain(frames.iter().map(|g| {
            wider(
                format!("frames {} to {}", g.left, g.right),
                g.least,
                g.placed,
                pinned && !g.free,
            )
        }))
        .collect();
    if room.gaps.is_none() {
        return match &room.conflict {
            None => format!("{head} wouldn't let them all hold."),
            Some(conflict) => describe(
                conflict,
                locate,
                &format!(
                    "{head} wouldn't let them all hold: whatever the gaps between the rows and \
                     the frames, every row's order and x within its frame kept"
                ),
            ),
        };
    }
    if widened.is_empty() {
        let head = if room.of.is_empty() {
            "More room between the rows and the frames"
        } else {
            room.of.as_str()
        };
        return format!(
            "{head} may still help, but the room's solve already holds at the gaps as placed, so \
             no least widening was found."
        );
    }
    let between: Vec<String> = room.frames.iter().map(|g| g.least.to_string()).collect();
    // Each frame's gaps, in the order in which its first gap comes, as a
    // dict's keys keep it.
    let mut order: Vec<&str> = Vec::new();
    let mut by_frame: HashMap<&str, Vec<String>> = HashMap::new();
    for g in gaps {
        by_frame
            .entry(g.frame.as_str())
            .or_insert_with(|| {
                order.push(g.frame.as_str());
                Vec::new()
            })
            .push(g.least.to_string());
    }
    let each: Vec<String> = order
        .iter()
        .map(|frame| format!("{frame}'s gaps=[{}]", by_frame[frame].join(", ")))
        .collect();
    let own = if each.is_empty() {
        String::new()
    } else {
        format!(
            ", and the frames' own, top to bottom: {} nm",
            each.join("; ")
        )
    };
    format!(
        "{head} would let them all hold, at the least {}: frames' gaps=[{}] nm, \
         left to right{own}.",
        and_listed(&widened),
        between.join(", ")
    )
}

// ---------------------------------------------------------------------
// In the diagram's names (diagram.py's `located`).

const ROW: &str = "$row.";
const FRAME: &str = "$frame.";
const CENTRE: &str = "$centre.";

/// Where a name of the expansion's graph comes from in the diagram
/// (diagram.py's `Place`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    start: usize,
    end: usize,
    what: String,
    callers: Vec<(usize, usize)>,
}

fn place_of(origin: &Origin) -> Place {
    Place {
        start: origin.start as usize,
        end: origin.end as usize,
        what: origin.what.clone(),
        callers: origin
            .callers
            .iter()
            .map(|caller| (caller.start as usize, caller.end as usize))
            .collect(),
    }
}

/// Each name of the graph by its place, the last of a name standing
/// (`places`).
fn places(expanded: &Expanded) -> HashMap<String, Place> {
    expanded
        .provenance
        .iter()
        .map(|origin| (origin.name.clone(), place_of(origin)))
        .collect()
}

/// Each of the lowering's own variables that the expansion places
/// (`variables`).
fn variables(expanded: &Expanded) -> HashMap<String, Place> {
    let mut found: HashMap<String, Place> = HashMap::new();
    for origin in &expanded.provenance {
        if !origin.row.is_empty() {
            found
                .entry(format!("{ROW}{}", origin.row))
                .or_insert_with(|| Place {
                    start: origin.start as usize,
                    end: origin.end as usize,
                    what: format!(
                        "the offset of the row `{}`, as the rows place it",
                        origin.row
                    ),
                    callers: Vec::new(),
                });
        }
    }
    for frame in &expanded.frames {
        if !frame.name.is_empty() {
            let label = if frame.label.is_empty() {
                format!("named by its top labelled band's label, `{}`", frame.name)
            } else {
                format!("`{}`", frame.label)
            };
            found.insert(
                format!("{FRAME}{}", frame.name),
                Place {
                    start: frame.start as usize,
                    end: frame.end as usize,
                    what: format!("the offset of the frame {label}, as the rows place it"),
                    callers: Vec::new(),
                },
            );
        }
    }
    let traced = places(expanded);
    let correspondences = expanded
        .graph
        .as_option()
        .map(|graph| graph.correspondences.as_slice())
        .unwrap_or_default();
    for correspondence in correspondences {
        if let Some(at) = traced.get(&correspondence.name) {
            found.insert(
                format!("{CENTRE}{}", correspondence.name),
                Place {
                    start: at.start,
                    end: at.end,
                    what: format!("the free centre of {}", at.what),
                    callers: at.callers.clone(),
                },
            );
        }
    }
    found
}

/// What the Python's `located` raised where it failed: its class and its
/// words, a UnicodeDecodeError, which its caller caught as a ValueError, of
/// a place's bytes of no UTF-8, or the IndexError of an open pair of no
/// items, which ended it in a traceback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: &'static str,
    pub words: String,
}

/// `bytes` decoded as UTF-8, reporting invalid bytes in Rust's `Utf8Error`
/// wording.
fn decoded(bytes: &[u8]) -> Result<&str, Raised> {
    std::str::from_utf8(bytes).map_err(|error| Raised {
        class: "UnicodeDecodeError",
        words: error.to_string(),
    })
}

#[cfg(test)]
thread_local! {
    /// The bytes that the scans of statements' calls read on this thread,
    /// which a test counts.
    static SCANNED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// The bytes that the places' positions read on this thread, which a
    /// test counts.
    static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A diagram's or a script's text, with where each of its newlines stands,
/// found once, so that a place's line is found without reading the text
/// before it again.
struct Source<'t> {
    text: &'t [u8],
    newlines: Vec<usize>,
    /// Where each call that a statement opens closes (`closes`), indexed
    /// once a statement asks.
    closes: std::cell::OnceCell<Vec<usize>>,
}

impl<'t> Source<'t> {
    fn new(text: &'t [u8]) -> Source<'t> {
        #[cfg(test)]
        READ.with(|read| read.set(read.get() + text.len()));
        let newlines = text
            .iter()
            .enumerate()
            .filter(|&(_, &byte)| byte == b'\n')
            .map(|(at, _)| at)
            .collect();
        Source {
            text,
            newlines,
            closes: std::cell::OnceCell::new(),
        }
    }

    /// Of the byte `offset`: its line and column, from 1, the column in
    /// characters, and its line's start and end, in bytes (`_position`).
    fn position(&self, offset: usize) -> Result<(usize, usize, usize, usize), Raised> {
        let before = self.newlines.partition_point(|&newline| newline < offset);
        let start = before.checked_sub(1).map_or(0, |at| self.newlines[at] + 1);
        let end = self
            .newlines
            .get(before)
            .copied()
            .unwrap_or(self.text.len());
        #[cfg(test)]
        READ.with(|read| read.set(read.get() + offset - start));
        let column = decoded(&self.text[start..offset])?.chars().count() + 1;
        Ok((before + 1, column, start, end))
    }
}

/// `message` at `place` in the file `path`, as the front end renders a
/// diagnostic (`render`).
fn render(path: &str, source: &Source<'_>, place: &Place, message: &str) -> Result<String, Raised> {
    let text = source.text;
    let start = place.start.min(text.len());
    let end = start.max(place.end.min(text.len()));
    let (line, column, line_start, line_end) = source.position(start)?;
    let width = decoded(&text[start..end.min(line_end).max(start)])?
        .chars()
        .count()
        .max(1);
    Ok(format!(
        "{path}:{line}:{column}: {message}\n{}\n{}{}\n",
        decoded(&text[line_start..line_end])?,
        " ".repeat(column - 1),
        "^".repeat(width)
    ))
}

/// `message` at `place`, then each of its callers, `called here` (`shown`).
fn shown(path: &str, source: &Source<'_>, place: &Place, message: &str) -> Result<String, Raised> {
    let mut written = render(path, source, place, message)?;
    for &(start, end) in &place.callers {
        let caller = Place {
            start,
            end,
            what: String::new(),
            callers: Vec::new(),
        };
        written.push_str(&render(path, source, &caller, "called here")?);
    }
    Ok(written)
}

/// `path:line:column` of the byte `start` of `text`, as diagram.py's `_at`
/// gives a place's: a meet's, which `met` names.
pub fn located_at(path: &str, text: &[u8], start: usize) -> Result<String, Raised> {
    let place = Place {
        start,
        end: start,
        what: String::new(),
        callers: Vec::new(),
    };
    at(path, &Source::new(text), &place)
}

/// `path:line:column` of `place` (`_at`).
fn at(path: &str, source: &Source<'_>, place: &Place) -> Result<String, Raised> {
    let (line, column, _, _) = source.position(place.start.min(source.text.len()))?;
    Ok(format!("{path}:{line}:{column}"))
}

/// What holds each node and segment of the graph in the diagram, and those
/// words in the index's order (`_holders`).
fn holders(expanded: &Expanded) -> (HashMap<String, String>, Vec<String>) {
    let mut by_node: HashMap<&str, Vec<String>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for frame in &expanded.frames {
        let mut held: Vec<(String, Vec<&str>)> = frame
            .tracks
            .iter()
            .map(|track| {
                (
                    format!("the track `{}`", track.label),
                    track
                        .wires
                        .iter()
                        .flat_map(|wire| wire.stops.iter().map(String::as_str))
                        .collect(),
                )
            })
            .collect();
        held.extend(frame.columns.iter().map(|column| {
            (
                format!("the column `{}`", column.label),
                column.nodes.iter().map(String::as_str).collect(),
            )
        }));
        for (words, nodes) in held {
            order.push(words.clone());
            for node in nodes {
                by_node.entry(node).or_default().push(words.clone());
            }
        }
    }
    let mut holder: HashMap<String, String> = by_node
        .iter()
        .map(|(node, words)| (node.to_string(), words[0].clone()))
        .collect();
    let segments = expanded
        .graph
        .as_option()
        .map(|graph| graph.segments.as_slice())
        .unwrap_or_default();
    let none: Vec<String> = Vec::new();
    for segment in segments {
        let start = by_node.get(segment.start.as_str()).unwrap_or(&none);
        let end = by_node.get(segment.end.as_str()).unwrap_or(&none);
        let both: Vec<&String> = start.iter().filter(|words| end.contains(words)).collect();
        let either = both
            .first()
            .copied()
            .or_else(|| start.first())
            .or_else(|| end.first());
        if let Some(words) = either {
            holder.insert(segment.name.clone(), words.clone());
        }
    }
    (holder, order)
}

const UNHELD: &str = "what no track or column holds";

/// The pairs whose order a pass left open, grouped by the diagram's tracks
/// and columns that hold their two items, the most pairs first (`_pairs`):
/// the IndexError of a pair of no items, as `held[0]` raised it.
fn pairs<'o>(
    open: &'o OpenChoices,
    expanded: &Expanded,
) -> Result<Vec<(String, Vec<&'o OpenPair>)>, Raised> {
    let (holder, order) = holders(expanded);
    let rank: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(k, words)| (words.as_str(), k))
        .collect();
    let mut keys: Vec<(String, String)> = Vec::new();
    let mut groups: HashMap<(String, String), Vec<&OpenPair>> = HashMap::new();
    for pair in &open.pairs {
        let mut held: Vec<String> = pair
            .items
            .iter()
            .take(2)
            .map(|item| {
                holder
                    .get(item)
                    .cloned()
                    .unwrap_or_else(|| UNHELD.to_string())
            })
            .collect();
        held.sort_by_key(|words| rank.get(words.as_str()).copied().unwrap_or(rank.len()));
        let (Some(first), Some(last)) = (held.first(), held.last()) else {
            return Err(Raised {
                class: "IndexError",
                words: "list index out of range".to_string(),
            });
        };
        let key = (first.clone(), last.clone());
        if !groups.contains_key(&key) {
            keys.push(key.clone());
        }
        groups.entry(key).or_default().push(pair);
    }
    let mut found: Vec<((String, String), Vec<&OpenPair>)> = keys
        .into_iter()
        .map(|key| {
            let pairs = groups.remove(&key).unwrap_or_default();
            (key, pairs)
        })
        .collect();
    found.sort_by_key(|(_, pairs)| std::cmp::Reverse(pairs.len()));
    Ok(found
        .into_iter()
        .map(|((first, second), pairs)| {
            let words = if first != second {
                format!("between {first} and {second}")
            } else if first == UNHELD {
                "between things that no track or column holds".to_string()
            } else {
                format!("within {first}")
            };
            (words, pairs)
        })
        .collect())
}

/// Where the statements that shrink a stick diagram's solve are found,
/// which only a diagram has (diagram.py's `_choices_note`): the cuts and the
/// gaps that a drawing chose, with the statement that states each as chosen
/// where it has one: a gap's needs its bands or frames labelled. None where
/// the pass left no room or gap open, for the single-cut pass, whose solve
/// they don't shrink (`shrinks`), or for a script, whose drawings write no
/// such record.
fn choices_note(pass: Pass, open: &OpenChoices, writer: &str) -> Option<String> {
    if writer != "diagram" || matches!(pass, Pass::SingleCut) {
        return None;
    }
    let mut states: Vec<&str> = Vec::new();
    if !open.rooms.is_empty() {
        states.push("a via's cuts as `cuts = \"two_y\"` on its join");
    }
    if open.row_gaps != 0 || open.frame_gaps != 0 {
        states.push("a gap as `exact_gap(ground, m1, 515)` where its bands or frames are labelled");
    }
    if states.is_empty() {
        return None;
    }
    Some(format!(
        "What a version of the diagram that drew chose is in `bazel build \
         :<block>_<pdk>_choices`, with the statement that states each as chosen where it \
         has one: {}.",
        states.join(" and ")
    ))
}

/// What a work limit's pass left open, in the diagram's names, as notes
/// (`_left_open`): where to find what a drawing chose first, then the long
/// lists.
fn left_open_notes(
    pass: Pass,
    open: &OpenChoices,
    expanded: &Expanded,
    locate: &dyn Fn(&str) -> String,
    writer: &str,
) -> Vec<String> {
    let mut notes: Vec<String> = choices_note(pass, open, writer).into_iter().collect();
    // `_named` grouped them already, and found none of no items.
    let grouped = pairs(open, expanded).unwrap_or_default();
    if !grouped.is_empty() {
        let mut lines = vec![
            "The pairs whose order it left open, by the tracks and the columns of the diagram \
             that hold their items, the most pairs first:"
                .to_string(),
        ];
        for (words, pairs) in &grouped {
            lines.push(format!(
                "  {words}, {}:",
                counted(pairs.len() as i64, "pair", "pairs")
            ));
            for pair in pairs {
                let items: Vec<String> = pair.items.iter().map(|item| locate(item)).collect();
                lines.push(format!("    {}", items.join(" and ")));
            }
        }
        notes.push(lines.join("\n"));
    }
    let rooms: Vec<String> = open.rooms.iter().map(|room| locate(room)).collect();
    if let Some((last, rest)) = rooms.split_last() {
        let listed = format!(
            "{}{}{last}",
            rest.join(", "),
            if rooms.len() > 1 { " and " } else { "" }
        );
        notes.push(format!(
            "The choices of vias' cuts that it left open, each named by the first via of its \
             group, which stands for the vias that choose their cuts with it: {listed}."
        ));
    }
    notes
}

/// Of an unproven separation of more than one pair, each pair (`_lacks`).
fn lacks_notes(error: &Unproven, locate: &dyn Fn(&str) -> String) -> Vec<String> {
    if error.lacks.len() < 2 {
        return Vec::new();
    }
    let mut lines =
        vec!["The pairs of shapes that the proof lacks a separation between:".to_string()];
    for lack in &error.lacks {
        let shapes: Vec<String> = [
            (&lack.first, &lack.first_layer, &lack.first_fill),
            (&lack.second, &lack.second_layer, &lack.second_fill),
        ]
        .into_iter()
        .map(|(owner, layer, fill)| {
            let by = if fill.is_empty() {
                String::new()
            } else {
                format!(", the fill {}", locate(fill))
            };
            format!("{} ({layer}{by})", locate(owner))
        })
        .collect();
        lines.push(format!("  {}", shapes.join(" and ")));
    }
    vec![lines.join("\n")]
}

/// Formats backticked column labels as `` `a` ``, `` `a` and `b` ``, or
/// `` `a`, `b` and `c` ``.
fn listed_columns(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// Stick-diagram note when an `Unproven` same-net separation names two
/// opposite-direction escapes/stubs (or their vias) on the same wire that did
/// not pair into a construction. Inspects `expanded.graph` and
/// `expanded.frames` directly without reading name spellings.
fn facing_unpaired_note(error: &Unproven, expanded: &Expanded) -> Option<String> {
    let Lacking::Unseparated(u) = &error.lacking else {
        return None;
    };
    if !u.one_net || u.first_layer != u.second_layer {
        return None;
    }
    let layer = u.first_layer.as_str();
    let graph = expanded.graph.as_option()?;
    let mut pins: HashSet<&str> = HashSet::new();
    let mut vias: HashMap<&str, &str> = HashMap::new();
    for n in &graph.nodes {
        match &n.kind {
            Some(node::Kind::Pin(p)) => {
                pins.insert(p.name.as_str());
            }
            Some(node::Kind::Via(v)) => {
                vias.insert(v.name.as_str(), v.bottom.as_str());
            }
            _ => {}
        }
    }
    let vertical = |dir: Option<segment::Direction>| {
        dir.filter(|d| matches!(d, segment::Direction::UP | segment::Direction::DOWN))
    };
    let via_escape_dirs = |via: &str, bottom: &str| -> Vec<segment::Direction> {
        let mut dirs: Vec<segment::Direction> = graph
            .segments
            .iter()
            .filter(|s| s.layer == bottom && s.end == via && pins.contains(s.start.as_str()))
            .filter_map(|s| vertical(s.direction.as_known()))
            .collect();
        dirs.sort_by_key(|d| *d as i32);
        dirs.dedup();
        dirs
    };
    let escape_of = |name: &str| -> Option<(segment::Direction, &str)> {
        if let Some(s) = graph.segments.iter().find(|s| {
            s.name == name
                && s.layer == layer
                && pins.contains(s.start.as_str())
                && vias.contains_key(s.end.as_str())
        }) {
            return Some((vertical(s.direction.as_known())?, s.end.as_str()));
        }
        let (&via, &bottom) = vias.get_key_value(name)?;
        match via_escape_dirs(via, bottom).as_slice() {
            &[dir] => Some((dir, via)),
            _ => None,
        }
    };
    let (dir1, via1) = escape_of(&u.first)?;
    let (dir2, via2) = escape_of(&u.second)?;
    if via1 == via2 || dir1 == dir2 {
        return None;
    }
    // Locate the wire whose stops contain both plain vias.
    let mut found_wire = None;
    'frames: for frame in &expanded.frames {
        for track in &frame.tracks {
            for wire in &track.wires {
                if let (Some(i1), Some(i2)) = (
                    wire.stops.iter().position(|s| s == via1),
                    wire.stops.iter().position(|s| s == via2),
                ) {
                    found_wire = Some((track.label.as_str(), wire, i1, i2));
                    break 'frames;
                }
            }
        }
    }
    let (track, wire, i1, i2) = found_wire?;
    let mut col_of: HashMap<&str, &str> = HashMap::new();
    for frame in &expanded.frames {
        for col in &frame.columns {
            for node in &col.nodes {
                col_of.insert(node.as_str(), col.label.as_str());
            }
        }
    }
    let has_pin_escape = |node: &str| {
        vias.get(node)
            .is_some_and(|&bottom| !via_escape_dirs(node, bottom).is_empty())
    };
    let (lo, hi) = (i1.min(i2), i1.max(i2));
    let mut cols_between: Vec<&str> = Vec::new();
    for stop in &wire.stops[lo + 1..hi] {
        // A column station rising directly from an intermediate contact via
        // (`centred_on`) has an incoming pin escape and may share brackets with both
        // joins, so only plain fixed column stops count as written between them.
        if let Some(&label) = col_of.get(stop.as_str())
            && !has_pin_escape(stop.as_str())
            && !cols_between.contains(&label)
        {
            cols_between.push(label);
        }
    }
    if !cols_between.is_empty() {
        let cols = listed_columns(&cols_between);
        return Some(format!(
            "These two joins face each other on the wire of {:?} on `{track}`, with {cols} \
             written between them, so each took a via of its own instead of sharing a \
             construction: move {cols} beside both joins (or into brackets with both), or put \
             each row's join on a wire of its own on separate tracks.",
            wire.net
        ));
    }
    let mut cols_split: Vec<&str> = Vec::new();
    for n in &graph.nodes {
        let Some(node::Kind::Via(v)) = &n.kind else {
            continue;
        };
        let (Some(on), Some(&label)) = (v.on.as_option(), col_of.get(v.name.as_str())) else {
            continue;
        };
        let (Some(a), Some(b)) = (
            wire.stops.iter().position(|s| s == &on.first),
            wire.stops.iter().position(|s| s == &on.second),
        ) else {
            continue;
        };
        let span = a.min(b)..=a.max(b);
        if span.contains(&i1) != span.contains(&i2) && !cols_split.contains(&label) {
            cols_split.push(label);
        }
    }
    if !cols_split.is_empty() {
        let cols = listed_columns(&cols_split);
        return Some(format!(
            "These two joins face each other on the wire of {:?} on `{track}`, while {cols} \
             lands over only one of them (for example in brackets with one and not the other, or \
             narrowed by `centred_on`), so each took a via of its own instead of sharing a \
             construction: write {cols} in brackets with both (or outside brackets beside both), \
             or put each row's join on a wire of its own on separate tracks.",
            wire.net
        ));
    }
    let mut cols_on: Vec<&str> = Vec::new();
    for via in [via1, via2] {
        if let Some(&label) = col_of.get(via)
            && !cols_on.contains(&label)
        {
            cols_on.push(label);
        }
    }
    if !cols_on.is_empty() {
        let cols = listed_columns(&cols_on);
        return Some(format!(
            "These two joins face each other on the wire of {:?} on `{track}`, with {cols} \
             rising directly from one of them, so each took a via of its own instead of sharing a \
             construction: land {cols} among both joins rather than directly over one, or put \
             each row's join on a wire of its own on separate tracks.",
            wire.net
        ));
    }
    Some(format!(
        "These two joins face each other on the wire of {:?} on `{track}`, but each took a via \
         of its own instead of sharing a construction (only two contacts, two gate straps, or two \
         rows' feet of the same group and brackets pair): put each row's join on a wire of its \
         own on separate tracks, or adjust the wire so the two can pair.",
        wire.net
    ))
}

/// A placed child's pin that a node of the graph stands at: its row of cells,
/// its instance there, and its port in the instance's words, `t0b` or `vss.2`.
fn child_pin<'e>(
    node: &str,
    expanded: &'e Expanded,
    declared: &Declarations,
) -> Option<(String, String, &'e str)> {
    let graph = expanded.graph.as_option()?;
    let source = graph.nodes.iter().find_map(|n| match &n.kind {
        Some(node::Kind::Pin(p)) if p.name == node => Some(p.source.as_str()),
        _ => None,
    })?;
    let rows = declared.frames.iter().flat_map(|frame| &frame.rows);
    rows.filter_map(|row| match &row.row {
        Some(declared_row::Row::Instances(cells)) => Some((row_name(row), cells)),
        _ => None,
    })
    .find_map(|(row, cells)| {
        let right = cells.right.as_option().map(|right| right.names.as_slice());
        let mut instances = cells.left.iter().chain(right.unwrap_or_default());
        instances.find_map(|instance| {
            let port = source.strip_prefix(&format!("{row}.{instance}."))?;
            Some((row.to_string(), instance.clone(), port))
        })
    })
}

/// `failure` with the note of two pins of one placed child too near for a
/// straight run each (`near_child_pins_note`) after its own notes, of the
/// rows' declarations `declared`, a diagram's or a script's; None for a
/// failure that has no such note.
pub fn with_near_child_pins(
    failure: &Failure,
    expanded: &Expanded,
    declared: &Declarations,
    writer: &str,
) -> Option<Failure> {
    let Failure::Constraint(error) = failure else {
        return None;
    };
    let conflict = error.conflict.as_ref().filter(|_| error.held.is_none())?;
    let note = near_child_pins_note(conflict, expanded, declared, writer)?;
    let mut noted = error.clone();
    noted.notes.push(note);
    Some(Failure::Constraint(noted))
}

/// The note of a conflict that says only that two pins of one placed child
/// stand too near across for the straight runs up or down from them: which
/// pins, how far apart they can stand and what the order of the runs asks,
/// their landings with them, and the room of a landing's end pad where that
/// asks the most; and what to do, the child's pins and the tracks' order
/// first, as they may be the better fix, and a step of one run aside last.
/// None for any other conflict, whose remedy it can't tell: it takes the two
/// pins' windows, one order of a run at each, which alone asks for a distance,
/// and nothing else but points that share an x.
fn near_child_pins_note(
    conflict: &Conflict,
    expanded: &Expanded,
    declared: &Declarations,
    writer: &str,
) -> Option<String> {
    let factors = conflict.factors.as_ref()?;
    if !conflict.stopped.is_empty() || conflict.chooses || conflict.sites.is_some() {
        return None;
    }
    let one = BigInt::from(1);
    // The pins whose windows bound them from below and from above, and the
    // order's two points, left and right, with its row and its distance.
    let (mut lowest, mut highest, mut order) = (None, None, None);
    for (row, factor) in conflict.rows.iter().zip(factors) {
        if *factor.magnitude() != *one.magnitude() {
            return None;
        }
        // The row as the sum takes it: its terms at least `least`.
        let (sign, least) = if factor.sign() == Sign::Plus {
            (1, row.lower)
        } else {
            (-1, row.upper?.checked_neg()?)
        };
        let mut points: Vec<(&str, i64)> = Vec::new();
        for (variable, k) in &row.terms {
            match point_of(variable) {
                (point, "x") => points.push((point, sign * k)),
                (_, "") if variable.starts_with('$') => {}
                _ => return None,
            }
        }
        let twice = match points.as_slice() {
            &[(pin, 1)] => lowest.replace(pin).is_some(),
            &[(pin, -1)] => highest.replace(pin).is_some(),
            &[(_, a), (_, b)] if a == -b && row.upper == Some(0) && row.lower == 0 => false,
            &[(right, 1), (left, -1)] | &[(left, -1), (right, 1)] => {
                order.replace((left, right, row, least)).is_some()
            }
            _ => return None,
        };
        if twice {
            return None;
        }
    }
    let (left, right, row, needs) = order?;
    let (left_row, cell, left_port) = child_pin(lowest?, expanded, declared)?;
    let (right_row, other, right_port) = child_pin(highest?, expanded, declared)?;
    if (&left_row, &cell) != (&right_row, &other) {
        return None;
    }
    // Each point's run up or down that the order names, on one layer.
    let graph = expanded.graph.as_option()?;
    let run = |point: &str| {
        graph.segments.iter().find(|s| {
            (s.start == point || s.end == point)
                && row.names.contains(&s.name)
                && matches!(
                    s.direction.as_known(),
                    Some(segment::Direction::UP | segment::Direction::DOWN)
                )
        })
    };
    let layer = &run(left)?.layer;
    if *layer != run(right)?.layer {
        return None;
    }
    let needs = BigInt::from(needs) * conflict.grid;
    let apart = &needs - conflict.excess() * conflict.grid;
    // Pins that stand the other way round are ordered wrongly, not too near.
    if apart.sign() != Sign::Plus {
        return None;
    }
    let step = if writer == "script" {
        format!(
            "take one run a short way across on {layer} from its pin before it runs up or down \
             (procedural_layouts.md, \"Stepping a run aside\")"
        )
    } else {
        "write one column beside its pin, not on it, so that its wire steps across to it \
         (stick_format.md, \"Two pins too near for a column each\")"
            .to_string()
    };
    // Where the room of an end pad sets the distance, a step leaves it too.
    let (landing, clear) = if conflicts::keeps_end_room(row) {
        (
            "its landing and the room of an end pad, which the no_end_pads statement named above \
             would release,",
            "landing, with that room,",
        )
    } else {
        ("its landing,", "own landing")
    };
    Some(format!(
        "The placed cell `{cell}` lets its pins `{left_port}` and `{right_port}` stand at most \
         {} um apart across, and a straight run on {layer} at each, with {landing} needs {} um. \
         Moving the pins in the cell, or reordering the tracks that the runs go to, may be the \
         better fix. Else {step}, which helps where that pin's {clear} clears the other run.",
        um_big(&apart),
        um_big(&needs),
    ))
}

/// A contact or gate strap of a row of transistors, as the expansion's
/// provenance of its support says (`Origin.contact`, `Origin.gate`).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Terminal<'a> {
    contact: &'a str,
    row: &'a str,
    gate: bool,
}

/// Stick-diagram note where the two shapes that a proof lacks are of the
/// joins of a row's contacts and gate straps of one net, as a diode's are,
/// which names the other way to join them (stick_format.md, "Straps"): of a
/// contact and a gate strap that wires on tracks join, a strap; and of such a
/// strap beside another net's shape, the wires. Reads the graph and
/// the supports' provenance, no name's spelling.
fn diode_note(error: &Unproven, expanded: &Expanded) -> Option<String> {
    let (first_net, second_net) = match &error.lacking {
        Lacking::Corner(c) => (&c.net, &c.net),
        Lacking::Unfilled(u) => (&u.first_net, &u.second_net),
        Lacking::Unseparated(u) => (&u.first_net, &u.second_net),
    };
    let (first, second) = owners(&error.lacking);
    let graph = expanded.graph.as_option()?;
    let mut supports: HashMap<&str, Terminal<'_>> = HashMap::new();
    let mut contacts: HashMap<&str, Terminal<'_>> = HashMap::new();
    for o in expanded.provenance.iter().filter(|o| !o.contact.is_empty()) {
        let terminal = Terminal {
            contact: &o.contact,
            row: &o.row,
            gate: o.gate,
        };
        supports.insert(&o.name, terminal);
        contacts.insert(&o.contact, terminal);
    }
    let mut pins: HashMap<&str, Terminal<'_>> = HashMap::new();
    let mut junctions: HashSet<&str> = HashSet::new();
    let mut vias: HashSet<&str> = HashSet::new();
    for n in &graph.nodes {
        match &n.kind {
            Some(node::Kind::Pin(p)) => {
                if let Some(&terminal) = contacts.get(p.source.as_str()) {
                    pins.insert(&p.name, terminal);
                }
            }
            Some(node::Kind::Junction(j)) => {
                junctions.insert(&j.name);
            }
            Some(node::Kind::Via(v)) => {
                vias.insert(&v.name);
            }
            _ => {}
        }
    }
    let across = |s: &Segment| {
        matches!(
            s.direction.as_known(),
            Some(segment::Direction::LEFT | segment::Direction::RIGHT)
        )
    };
    // The names of each strap's pieces and joints, with its row, and the
    // contacts and gate straps that it joins: from a gate strap's pin across,
    // through the joints beside its contacts and its other gate straps, to one
    // of its contacts, or straight to one that faces it. A wire on a track
    // leaves a gate strap up or down, to a via, and a strap to another row
    // ends at a pin of that row.
    let of_strap = |s: &Segment, row: &str| {
        let ends = [&s.start, &s.end].map(|n| pins.get(n.as_str()));
        ends.iter().flatten().all(|t| t.row == row)
            && (across(s) || ends.iter().all(Option::is_some))
    };
    let mut strapped: HashMap<&str, &str> = HashMap::new();
    let mut joined: HashSet<&str> = HashSet::new();
    for s in &graph.segments {
        let ends = [&s.start, &s.end].map(|n| pins.get(n.as_str()).copied());
        let Some(gate) = ends.into_iter().flatten().find(|t| t.gate) else {
            continue;
        };
        if !of_strap(s, gate.row) {
            continue;
        }
        let mut names: HashSet<&str> = HashSet::from([s.name.as_str()]);
        let mut found: Vec<Terminal<'_>> = Vec::new();
        let mut open = vec![s];
        while let Some(piece) = open.pop() {
            for n in [piece.start.as_str(), piece.end.as_str()] {
                let pin = pins.get(n).filter(|t| t.row == gate.row);
                found.extend(pin);
                let joint = junctions.contains(n);
                if joint {
                    names.insert(n);
                }
                if !joint && !pin.is_some_and(|t| t.gate) {
                    continue;
                }
                for next in &graph.segments {
                    if (next.start == n || next.end == n)
                        && (joint || of_strap(next, gate.row))
                        && names.insert(&next.name)
                    {
                        open.push(next);
                    }
                }
            }
        }
        if found.iter().any(|t| !t.gate) {
            strapped.extend(names.into_iter().map(|n| (n, gate.row)));
            joined.extend(found.iter().map(|t| t.contact));
        }
    }
    if first_net != second_net {
        // One of the two is a strap's, the other another net's.
        let (row, net) = match (strapped.get(first), strapped.get(second)) {
            (Some(row), _) => (row, first_net),
            (None, Some(row)) => (row, second_net),
            (None, None) => return None,
        };
        return Some(format!(
            "The strap joins `{row}`'s contacts and gate straps of {net:?} on the row's own metal. \
             Where that leaves no room beside another net's, join them by wires \
             on tracks instead: `wire({net:?}, contacts({row}, {net:?}), c)` on a track on the \
             side of `{row}` that its contacts escape to and `wire({net:?}, gate({row}, {net:?}), \
             c)` on one on the other side, with `c` a column of {net:?}."
        ));
    }
    // Each contact or gate strap that a wire on a track joins, by its escape
    // to a via.
    let escapes: Vec<(&Segment, Terminal<'_>)> = graph
        .segments
        .iter()
        .filter(|s| !across(s) && vias.contains(s.end.as_str()))
        .filter_map(|s| Some((s, *pins.get(s.start.as_str())?)))
        .collect();
    let wired = |t: Terminal<'_>| escapes.iter().any(|(_, of)| *of == t);
    // A support as itself; an escape, or the via that it rises to, as the
    // contact or gate strap that it leaves.
    let terminal_of = |name: &str| -> Option<(Terminal<'_>, bool)> {
        if let Some(&terminal) = supports.get(name) {
            return Some((terminal, false));
        }
        escapes
            .iter()
            .find(|(s, _)| s.name == name || s.end == name)
            .map(|&(_, terminal)| (terminal, true))
    };
    let ((a, a_routed), (b, b_routed)) = (terminal_of(first)?, terminal_of(second)?);
    if a.row != b.row
        || a.gate == b.gate
        || !(a_routed || b_routed)
        || !(wired(a) && wired(b))
        || joined.contains(a.contact)
        || joined.contains(b.contact)
    {
        return None;
    }
    let (row, net) = (a.row, first_net);
    Some(format!(
        "One is of `{row}`'s contacts of {net:?} and the other of its gate straps of {net:?}, \
         which wires on tracks join. Where each contact stands beside a gate strap, as a \
         diode's does, a strap may join them on the row's own metal instead: \
         `strap({net:?}, contacts({row}, {net:?}), gate({row}, {net:?}))` among the frame's \
         `straps`, without the wire's `gate({row}, {net:?})`."
    ))
}

/// The names of the failure's records that `found` or `gap_decls` places,
/// each once, in the order first named (`_named`).
fn named(
    failure: &Failure,
    expanded: &Expanded,
    found: &HashMap<String, Place>,
    gap_decls: &HashMap<String, GapDecl<'_>>,
) -> Result<Vec<String>, Raised> {
    let labelled: HashSet<&str> = expanded
        .graph
        .as_option()
        .map(|graph| {
            graph
                .orders
                .iter()
                .filter(|order| !order.label.is_empty())
                .map(|order| order.name.as_str())
                .collect()
        })
        .unwrap_or_default();
    fn conflict_names(conflict: &Conflict, out: &mut Vec<String>) {
        for row in &conflict.rows {
            out.extend(row.names.iter().cloned());
            out.push(row.source.clone());
        }
        if let Some(sites) = &conflict.sites {
            for alt in &sites.alternatives {
                if let Some(sub) = &alt.conflict {
                    conflict_names(sub, out);
                }
            }
        }
    }
    let rows_names = |conflict: &Conflict| -> Vec<String> {
        let mut out = Vec::new();
        conflict_names(conflict, &mut out);
        out
    };
    let names: Vec<String> = match failure {
        Failure::Constraint(error) => error.conflict.as_ref().map(rows_names).unwrap_or_default(),
        Failure::Unproven(error) => {
            let (first, second) = owners(&error.lacking);
            let mut names = vec![first.to_string(), second.to_string()];
            if let Some(ruled_out) = &error.ruled_out {
                for ruled in &ruled_out.relations {
                    names.extend(ruled.order.items.iter().cloned());
                    names.extend(rows_names(&ruled.conflict));
                }
            }
            for lack in &error.lacks {
                names.extend([
                    lack.first.clone(),
                    lack.first_fill.clone(),
                    lack.second.clone(),
                    lack.second_fill.clone(),
                ]);
            }
            names
        }
        Failure::Unanchored(listed) | Failure::BoxDependent(listed) => listed
            .iter()
            .map(|name| point_of(name).0.to_string())
            .collect(),
        Failure::WorkLimit {
            open: Some(open), ..
        } => {
            let mut names: Vec<String> = pairs(open, expanded)?
                .into_iter()
                .flat_map(|(_, pairs)| {
                    pairs
                        .into_iter()
                        .flat_map(|pair| pair.items.iter().cloned())
                })
                .collect();
            names.extend(open.rooms.iter().cloned());
            names
        }
        _ => Vec::new(),
    };
    // Each once, in the order first named: the names kept, and a set of
    // them.
    let mut found_names: Vec<String> = Vec::new();
    let mut kept: HashSet<Kept> = HashSet::new();
    for name in names {
        if (found.contains_key(&name) || gap_decls.contains_key(&name))
            && !labelled.contains(name.as_str())
            && kept.insert(Kept(name.clone()))
        {
            found_names.push(name);
        }
    }
    Ok(found_names)
}

#[cfg(test)]
thread_local! {
    /// The names that the deduplication compared on this thread, which a
    /// test counts.
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A name kept by `named`'s deduplication, found by its hash, compared only
/// with a name of its hash.
#[derive(Debug)]
struct Kept(String);

impl PartialEq for Kept {
    fn eq(&self, other: &Kept) -> bool {
        #[cfg(test)]
        COMPARED.with(|compared| compared.set(compared.get() + 1));
        self.0 == other.0
    }
}

impl Eq for Kept {}

impl std::hash::Hash for Kept {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

// ---------------------------------------------------------------------
// A room in the diagram's gap statements (diagram.py's `_room_words`).

/// The name of the declared row `row`, "" for an item that is no row or
/// names none (`_row_name`).
fn row_name(row: &DeclaredRow) -> &str {
    use declared_row::Row as R;
    use placement_rust_proto::ledare::rows::value::Value as V;
    let value = match &row.row {
        Some(R::Transistors(row)) => return &row.name,
        Some(R::Taps(row)) => return &row.name,
        Some(R::Resistors(row)) => &row.name,
        Some(R::Capacitors(row)) => &row.name,
        Some(R::CapacitorUnits(row)) => &row.name,
        Some(R::Instances(row)) => &row.name,
        Some(R::Diodes(row)) => &row.name,
        _ => return "",
    };
    match value.as_option().and_then(|value| value.value.as_ref()) {
        Some(V::Str(name)) => name,
        _ => "",
    }
}

/// A declared gap statement indexed by its conflict-row provenance key
/// (`conflicts::row_gap_source` / `conflicts::frame_gap_source`), without
/// reading source text until a failure actually names it.
struct GapDecl<'d> {
    gap: &'d StatedGap,
    pair: (&'d str, &'d str),
    what: String,
}

fn gap_declarations(declared: &Declarations) -> HashMap<String, GapDecl<'_>> {
    let mut out = HashMap::new();
    for frame in &declared.frames {
        let names: Vec<&str> = frame.rows.iter().map(row_name).collect();
        for (k, gap) in frame.gaps.iter().enumerate() {
            if !gap.source.is_empty() && k + 1 < names.len() {
                let key = conflicts::row_gap_source(&frame.name, names[k], names[k + 1]);
                let what = if frame.name.is_empty() {
                    format!(
                        "the pinned gap between `{}` and `{}`",
                        names[k],
                        names[k + 1]
                    )
                } else {
                    format!(
                        "the pinned gap between `{}` and `{}` of frame `{}`",
                        names[k],
                        names[k + 1],
                        frame.name
                    )
                };
                out.insert(
                    key,
                    GapDecl {
                        gap,
                        pair: (names[k], names[k + 1]),
                        what,
                    },
                );
            }
        }
    }
    let frames: Vec<&str> = declared.frames.iter().map(|f| f.name.as_str()).collect();
    for (k, gap) in declared.gaps.iter().enumerate() {
        if !gap.source.is_empty() && k + 1 < frames.len() {
            let key = conflicts::frame_gap_source(frames[k], frames[k + 1]);
            let what = format!(
                "the pinned gap between frames `{}` and `{}`",
                frames[k],
                frames[k + 1]
            );
            out.insert(
                key,
                GapDecl {
                    gap,
                    pair: (frames[k], frames[k + 1]),
                    what,
                },
            );
        }
    }
    out
}

/// Distinct pinned-gap provenance keys referenced by `conflict` (its rows and
/// any site-alternative sub-conflicts) that exist in `gap_decls`, in order of
/// first appearance.
fn conflict_gap_keys(conflict: &Conflict, gap_decls: &HashMap<String, GapDecl<'_>>) -> Vec<String> {
    fn visit(
        conflict: &Conflict,
        gap_decls: &HashMap<String, GapDecl<'_>>,
        seen: &mut HashSet<String>,
        out: &mut Vec<String>,
    ) {
        for row in &conflict.rows {
            if let Some(key) = conflicts::row_gap_key(row)
                && gap_decls.contains_key(key)
                && seen.insert(key.to_string())
            {
                out.push(key.to_string());
            }
        }
        if let Some(sites) = &conflict.sites {
            for alt in &sites.alternatives {
                if let Some(sub) = &alt.conflict {
                    visit(sub, gap_decls, seen, out);
                }
            }
        }
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    visit(conflict, gap_decls, &mut seen, &mut out);
    out
}

/// Each frame's gaps between its rows that a statement states, by the
/// frame and the rows above and below them; and those between the frames,
/// by the frames left and right of them (`_stated_gaps`): of a key stated
/// twice, the last.
type Stated<'d> = (
    HashMap<(&'d str, &'d str, &'d str), &'d StatedGap>,
    HashMap<(&'d str, &'d str), &'d StatedGap>,
);

fn stated_gaps(declared: &Declarations) -> Stated<'_> {
    let mut rows = HashMap::new();
    for frame in &declared.frames {
        let names: Vec<&str> = frame.rows.iter().map(row_name).collect();
        for (k, gap) in frame.gaps.iter().enumerate() {
            if !gap.source.is_empty() && k + 1 < names.len() {
                rows.insert((frame.name.as_str(), names[k], names[k + 1]), gap);
            }
        }
    }
    let frames: Vec<&str> = declared.frames.iter().map(|f| f.name.as_str()).collect();
    let mut between = HashMap::new();
    for (k, gap) in declared.gaps.iter().enumerate() {
        if !gap.source.is_empty() && k + 1 < frames.len() {
            between.insert((frames[k], frames[k + 1]), gap);
        }
    }
    (rows, between)
}

/// The line that a gap's `source` names in its file: None where the source
/// names another file than `name`, its line number is not ASCII digits, or
/// the line number overflows `u64`.
fn source_line(source: &str, name: &str) -> Option<u64> {
    let (file, number) = source.rsplit_once(':').unwrap_or(("", source));
    if file != name || number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse::<u64>().ok()
}

/// Whether `byte` is one of the whitespace that `bytes.strip` strips.
fn ascii_space(byte: &u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c')
}

/// Whether `byte` can appear inside a Python/Stick identifier.
fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether `call` starts with `exact_gap(` or `least_gap(` (allowing optional
/// ASCII whitespace before `(`).
fn is_gap_call(call: &[u8]) -> bool {
    for prefix in [b"exact_gap".as_slice(), b"least_gap".as_slice()] {
        if let Some(rest) = call.strip_prefix(prefix) {
            let after = rest
                .iter()
                .position(|b| !ascii_space(b))
                .map_or(&[][..], |i| &rest[i..]);
            if after.starts_with(b"(") {
                return true;
            }
        }
    }
    false
}

/// If `call` is an `exact_gap(...)` or `least_gap(...)` call, extracts the
/// unquoted names of its first two positional arguments so callers can match
/// a gap's row/frame pair without scanning later arguments such as `why = ...`.
fn gap_pair_args(call: &[u8]) -> Option<(&[u8], &[u8])> {
    if !is_gap_call(call) || !call.ends_with(b")") {
        return None;
    }
    let open = call.iter().position(|&b| b == b'(')?;
    let args = &call[open + 1..call.len() - 1];
    let mut found: Vec<&[u8]> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut depth: usize = 0;
    while i < args.len() && found.len() < 2 {
        let b = args[i];
        if let Some(quote) = [b"\"\"\"".as_slice(), b"'''", b"\"", b"'"]
            .into_iter()
            .find(|q| args[i..].starts_with(q))
        {
            i += quote.len();
            while i < args.len() {
                if args[i] == b'\\' {
                    i = (i + 2).min(args.len());
                } else if args[i..].starts_with(quote) {
                    i += quote.len();
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if matches!(b, b'(' | b'[' | b'{') {
            depth += 1;
        } else if matches!(b, b')' | b']' | b'}') {
            depth = depth.saturating_sub(1);
        } else if b == b',' && depth == 0 {
            found.push(&args[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    if found.len() < 2 && start <= args.len() {
        found.push(&args[start..]);
    }
    fn clean(slice: &[u8]) -> Option<&[u8]> {
        let s = slice
            .iter()
            .position(|b| !ascii_space(b))
            .map_or(&[][..], |p| &slice[p..]);
        let e = s.len() - s.iter().rev().take_while(|b| ascii_space(b)).count();
        let s = &s[..e];
        if s.is_empty() {
            return None;
        }
        if s.len() >= 2
            && ((s[0] == b'"' && s[s.len() - 1] == b'"')
                || (s[0] == b'\'' && s[s.len() - 1] == b'\''))
        {
            Some(&s[1..s.len() - 1])
        } else {
            Some(s)
        }
    }
    let [first, second] = found.as_slice() else {
        return None;
    };
    Some((clean(first)?, clean(second)?))
}

/// The place of the statement that starts on the line that `gap_source` names,
/// `file:line`, of the text that `source` holds, the file `name`: when the
/// line holds a single call, from its callee (or first character) to the
/// parenthesis that closes its call, strings and their brackets skipped (or to
/// the line's end, a separating comma left out, where no call closes); when
/// multiple comma/semicolon-separated items share the line, only the unique
/// `exact_gap`/`least_gap` call whose first two arguments match `pair`, or
/// `None` when ambiguous so callers fall back to `gap_source` rather than
/// blaming the wrong call.
fn statement_for(
    gap_source: &str,
    name: &str,
    source: &Source<'_>,
    pair: Option<(&str, &str)>,
) -> Option<Place> {
    let line = source_line(gap_source, name)?;
    let lines = source.newlines.len() as u64 + 1;
    if !(1..=lines).contains(&line) {
        return None;
    }
    let k = (line - 1) as usize;
    let start = if k == 0 {
        0
    } else {
        source.newlines[k - 1] + 1
    };
    let end = source.newlines.get(k).copied().unwrap_or(source.text.len());
    let text = &source.text[start..end];
    let kept = text.len() - text.iter().rev().take_while(|b| ascii_space(b)).count();
    let body = &text[..kept];
    let first = start + body.iter().take_while(|b| ascii_space(b)).count();
    let make_place = |s: usize, e: usize| Place {
        start: s,
        end: e,
        what: String::new(),
        callers: Vec::new(),
    };
    // Scan top-level comma/semicolon-separated items starting on this line.
    let mut items: Vec<(usize, usize, bool)> = Vec::new();
    let mut pos = first;
    while pos < end {
        while pos < end && ascii_space(&source.text[pos]) {
            pos += 1;
        }
        if pos >= end || source.text[pos] == b'#' {
            break;
        }
        let Some(rel_open) = source.text[pos..end].iter().position(|&b| b == b'(') else {
            if !items.is_empty() {
                items.push((pos, end, false));
            }
            break;
        };
        let opened = pos + rel_open;
        let prefix = &source.text[pos..opened];
        if prefix.iter().any(|&b| matches!(b, b'#' | b'"' | b'\'')) {
            if !items.is_empty() {
                items.push((pos, end, false));
            }
            break;
        }
        if let Some(sep) = prefix.iter().position(|&b| matches!(b, b',' | b';')) {
            items.push((pos, pos + sep, false));
            pos += sep + 1;
            continue;
        }
        // If a wrapper prefix such as `statements = [` precedes the callee,
        // anchor the call at its callee identifier rather than the prefix.
        let mut callee_end = opened;
        while callee_end > pos && ascii_space(&source.text[callee_end - 1]) {
            callee_end -= 1;
        }
        let mut callee_start = callee_end;
        while callee_start > pos
            && (is_ident_byte(source.text[callee_start - 1])
                || source.text[callee_start - 1] == b'.')
        {
            callee_start -= 1;
        }
        let call_start = if callee_start < callee_end {
            callee_start
        } else {
            pos
        };
        let Some(item_end) = call_end(source, call_start, end) else {
            if !items.is_empty() {
                items.push((pos, end, false));
            }
            break;
        };
        items.push((call_start, item_end, true));
        if item_end >= end {
            break;
        }
        pos = item_end;
        while pos < end && ascii_space(&source.text[pos]) {
            pos += 1;
        }
        if pos < end && matches!(source.text[pos], b',' | b';') {
            pos += 1;
            continue;
        }
        break;
    }
    match items.as_slice() {
        [] => {
            let to = if body.ends_with(b",") {
                body.len() - 1
            } else {
                body.len()
            };
            Some(make_place(first, start + to))
        }
        [(s, e, true)] => Some(make_place(*s, *e)),
        _ => {
            let (a, b) = pair?;
            if a.is_empty() || b.is_empty() {
                return None;
            }
            let (ab, bb) = (a.as_bytes(), b.as_bytes());
            let matched: Vec<(usize, usize)> = items
                .iter()
                .filter(|&&(s, e, is_call)| {
                    is_call
                        && matches!(
                            gap_pair_args(&source.text[s..e]),
                            Some((x, y)) if (x == ab && y == bb) || (x == bb && y == ab)
                        )
                })
                .map(|&(s, e, _)| (s, e))
                .collect();
            match matched.as_slice() {
                [(s, e)] => Some(make_place(*s, *e)),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
fn statement(gap_source: &str, name: &str, source: &Source<'_>) -> Option<Place> {
    statement_for(gap_source, name, source, None)
}

/// The offset just past the parenthesis that closes the call that starts
/// at `start` in `source`'s text, on the line that ends at `line_end`: its
/// first `(`, on that line, and every bracket after it counted, strings
/// skipped, a triple-quoted one whole; None where it opens none, or no
/// bracket closes it (`_call_end`). Its `(` is looked for on its line
/// alone, as one past it is refused; and where it closes is read of the
/// text's index of calls (`closes`), made once, so that statements whose
/// scans would each read the text to its end, as one that starts in a
/// string's last line reads past it, read it once in all.
fn call_end(source: &Source<'_>, start: usize, line_end: usize) -> Option<usize> {
    let text = source.text;
    let opened = start + text[start..line_end].iter().position(|&b| b == b'(')?;
    let closes = source.closes.get_or_init(|| closes(text));
    match closes[opened + 1] {
        NONE => None,
        closed => Some(closed + 1),
    }
}

/// No offset, in the index of calls.
const NONE: usize = usize::MAX;

/// The quotes that open a string, as `_call_end` reads them: a double, a
/// single, and each tripled.
const QUOTES: [&[u8]; 4] = [b"\"", b"'", b"\"\"\"", b"'''"];

/// Of each offset of `text`, and its end, where `_call_end`'s scan, there
/// at a depth of one bracket, meets the bracket that closes it, or `NONE`
/// where none does: found from the text's end back, as the scan from an
/// offset goes on only from offsets past it, each a function of its own
/// offset alone, a string's end (`string_ends`) among them. Each offset is
/// read a constant number of times.
fn closes(text: &[u8]) -> Vec<usize> {
    let ends: Vec<Vec<usize>> = QUOTES
        .iter()
        .map(|quote| string_ends(text, quote))
        .collect();
    let end_of = |quote: usize, at: usize| ends[quote].get(at).copied().unwrap_or(NONE);
    let mut closes = vec![NONE; text.len() + 1];
    for at in (0..text.len()).rev() {
        #[cfg(test)]
        SCANNED.with(|scanned| scanned.set(scanned.get() + 1));
        let after = |end: usize| if end == NONE { NONE } else { closes[end] };
        let byte = text[at];
        closes[at] = if text[at..].starts_with(QUOTES[2]) {
            after(end_of(2, at + 3))
        } else if text[at..].starts_with(QUOTES[3]) {
            after(end_of(3, at + 3))
        } else if byte == b'"' {
            after(end_of(0, at + 1))
        } else if byte == b'\'' {
            after(end_of(1, at + 1))
        } else if b"([{".contains(&byte) {
            match closes[at + 1] {
                NONE => NONE,
                inner => closes[inner + 1],
            }
        } else if b")]}".contains(&byte) {
            at
        } else {
            closes[at + 1]
        };
    }
    closes
}

/// Of each offset of `text`, and two past its end, the offset just past the
/// `quote` that closes a string whose text starts there, each byte after a
/// backslash skipped, or `NONE` where nothing closes it (`_string_end`):
/// found from the text's end back, as the scan from an offset goes on only
/// from offsets past it.
fn string_ends(text: &[u8], quote: &[u8]) -> Vec<usize> {
    let mut ends = vec![NONE; text.len() + 2];
    for at in (0..text.len()).rev() {
        #[cfg(test)]
        SCANNED.with(|scanned| scanned.set(scanned.get() + 1));
        ends[at] = if text[at] == b'\\' {
            ends[at + 2]
        } else if text[at..].starts_with(quote) {
            at + quote.len()
        } else {
            ends[at + 1]
        };
    }
    ends
}

/// The room said by the diagram's gap statements, which the rows'
/// declarations `declared` hold, in place of `rows'` and `frames'` gaps,
/// of the diagram's text `source`, named `name`,
/// written by its `writer` (diagram.py's `_room_words`): each gap that must
/// widen that a statement pins, at that statement's place, quoted whole,
/// with the least at which the conflict's rows hold and as placed; then,
/// by their rows' or frames' names, those that the lowering widens itself,
/// with their statements' places, and those that no statement states.
/// None where the room gives no gaps, or no statement pins one that it
/// widens. Refused as the Python raised: a UnicodeDecodeError where a
/// statement's bytes aren't UTF-8, a ValueError of a line's number that
/// `int` refuses.
fn room_words(
    room: &Room,
    declared: &Declarations,
    source: &Source<'_>,
    name: &str,
    writer: &str,
) -> Result<Option<String>, Raised> {
    if room.undetermined.is_some() {
        return Ok(None);
    }
    let Some(gaps) = &room.gaps else {
        return Ok(None);
    };
    let (rows, between) = stated_gaps(declared);
    let mut pinned: Vec<(&StatedGap, (&str, &str), i64, i64)> = Vec::new();
    let mut others: Vec<String> = Vec::new();
    let other = |named: String, least: i64, placed: i64, free: bool, gap: Option<&StatedGap>| {
        let said = format!(
            "{named} {least} nm (placed {placed}{})",
            if free { "" } else { ", pinned" }
        );
        match gap {
            None => said,
            Some(gap) => format!("{said}, stated at least at {}", gap.source),
        }
    };
    let wider_rows: Vec<_> = gaps.iter().filter(|g| g.least > g.placed).collect();
    let wider_frames: Vec<_> = room.frames.iter().filter(|g| g.least > g.placed).collect();
    for g in &wider_rows {
        let gap = rows
            .get(&(g.frame.as_str(), g.upper.as_str(), g.lower.as_str()))
            .copied();
        match gap {
            Some(gap) if !g.free => {
                pinned.push((gap, (g.upper.as_str(), g.lower.as_str()), g.least, g.placed))
            }
            _ => others.push(other(
                format!("{} to {}", g.upper, g.lower),
                g.least,
                g.placed,
                g.free,
                gap,
            )),
        }
    }
    for g in &wider_frames {
        let gap = between.get(&(g.left.as_str(), g.right.as_str())).copied();
        match gap {
            Some(gap) if !g.free => {
                pinned.push((gap, (g.left.as_str(), g.right.as_str()), g.least, g.placed))
            }
            _ => others.push(other(
                format!("frames {} to {}", g.left, g.right),
                g.least,
                g.placed,
                g.free,
                gap,
            )),
        }
    }
    if pinned.is_empty() {
        return Ok(None);
    }
    let where_ = match (room.framed, wider_rows.is_empty(), wider_frames.is_empty()) {
        (true, false, false) => "the rows and the frames",
        (true, _, false) => "the frames",
        _ => "the rows",
    };
    let head = if room.of.is_empty() {
        format!("More room between {where_}")
    } else {
        room.of.clone()
    };
    let mut lines = vec![format!(
        "{head} would let them all hold, at the least these, which the {writer} pins nearer: \
         raise each, or remove it to let the lowering derive the gap:"
    )];
    for (gap, pair, least, placed) in pinned {
        let words = format!("{least} nm at the least (placed {placed})");
        let Some(place) = statement_for(&gap.source, name, source, Some(pair)) else {
            lines.push(format!("{}: {words}", gap.source));
            continue;
        };
        let quoted = draw_choices::one_line(decoded(&source.text[place.start..place.end])?);
        let rendered = render(name, source, &place, &format!("{quoted}: {words}"))?;
        lines.push(rendered.trim_end_matches('\n').to_string());
    }
    if !others.is_empty() {
        lines.push(format!(
            "The lowering widens the others itself, at the least: {}.",
            and_listed(&others)
        ));
    }
    Ok(Some(lines.join("\n")))
}

/// What the failure's message adds of its room, as a ConstraintError's
/// `__str__` says it after `message`, its text but its room: the room that
/// `room` finds, asked for once, said by `words` where they say it, else as
/// it says itself, its routing objects named by `locate`; or why it
/// couldn't be found; or, where finding it met a work limit, the limit's
/// words in place of all, as `limit` says them, or, where `limit` raised,
/// why the room couldn't be found, that error's, as `ConstraintError.room`
/// catches what its finding raised.
fn with_room(
    message: String,
    room: RoomFound,
    locate: Locate<'_>,
    words: &dyn Fn(&Room) -> Result<Option<String>, Raised>,
    limit: &dyn Fn(&Failure) -> Result<String, Raised>,
) -> Result<String, Raised> {
    let unfound = |why: &str| {
        format!("{message}\nThe room between the rows that they need couldn't be found: {why}")
    };
    match room {
        RoomFound::Limit(met) => Ok(match limit(&met) {
            Ok(said) => said,
            Err(raised) => unfound(&format!("{}: {}", raised.class, raised.words)),
        }),
        RoomFound::Unfound(why) => Ok(unfound(&why)),
        RoomFound::None => Ok(message),
        RoomFound::Found(room) => {
            let said = match words(&room)? {
                Some(said) => said,
                None => room_describe(&room, locate),
            };
            Ok(format!("{message}\n{said}"))
        }
    }
}

/// A conflict's room, which its message asks for (`Asked`): what finds it,
/// called once, when the rest of the failure's text is written, as the
/// Python's error asked for it when its message was said.
pub struct Asked<'a> {
    pub find: Box<dyn FnOnce() -> RoomFound + 'a>,
}

/// The failure, a lowering's on the graph of `expanded`, as a drawing of
/// the diagram or script of `text`, named `name`, written by its `writer`,
/// writes it (diagram.py's `located`): each name of the diagram's in its
/// records by its place, and after its text each of those places; as its
/// text where it names nothing placed, or is of a class that `located`
/// leaves (a refusal, a work limit that left nothing open). Refused as the
/// Python raised (`Raised`): a UnicodeDecodeError where the text's bytes at
/// a place aren't UTF-8, an IndexError of an open pair of no items.
pub fn located(
    failure: &Failure,
    expanded: &Expanded,
    text: &[u8],
    name: &str,
    writer: &str,
) -> Result<String, Raised> {
    located_with(failure, expanded, text, name, writer, None, None)
}

/// `located`, with the rows' declarations `declared` (for citing pinned gap
/// statements on conflict rows, under `Where the diagram writes them:`, and
/// in `room_words`) and a conflict's room `asked`, where given: said after
/// its text and its places, as the Python's ConstraintError says it
/// (`with_room`), by the diagram's gap statements where they pin a gap that
/// it widens (`room_words`), its routing objects in the diagram's names; or
/// after a text that names nothing placed, as it says itself. The room is
/// asked for once the rest is written, so that a refusal in locating that
/// comes first asks for none, as the Python's error raised before its
/// message was said; a work limit met finding it is located as `located`
/// locates the failure.
pub fn located_with(
    failure: &Failure,
    expanded: &Expanded,
    text: &[u8],
    name: &str,
    writer: &str,
    declared: Option<&Declarations>,
    asked: Option<Asked<'_>>,
) -> Result<String, Raised> {
    let asked = asked.filter(|_| matches!(failure, Failure::Constraint(_)));
    let limit = |met: &Failure| located(met, expanded, text, name, writer);
    let mut found = variables(expanded);
    found.extend(places(expanded));
    let gap_decls = declared.map(gap_declarations).unwrap_or_default();
    // A conflict whose narrowing stopped with more rows than its words show,
    // of the drawing's parts: its rows by them (`Tally`), and of the places,
    // those of the items that its words name, each by the first of its
    // names that the expansion places, in place of every row's.
    let drawing = DrawingParts::of(expanded, writer == "script");
    let tally = match failure {
        Failure::Constraint(error) if error.held.is_none() => error
            .conflict
            .as_ref()
            .filter(|c| !c.stopped.is_empty() && c.rows.len() > c.shown())
            .and_then(|c| Tally::of(c, &drawing)),
        _ => None,
    };
    let stopped_gaps: Vec<String> = match (failure, &tally) {
        (Failure::Constraint(error), Some(_)) => error
            .conflict
            .as_ref()
            .map(|c| conflict_gap_keys(c, &gap_decls))
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let names = match &tally {
        Some(tally) => {
            let mut names: Vec<String> = Vec::new();
            for &(i, _) in &tally.items {
                if let Some(first) = drawing.items[i]
                    .members
                    .iter()
                    .find(|m| found.contains_key(m.as_str()))
                    && !names.contains(first)
                {
                    names.push(first.clone());
                }
            }
            // Include distinct sourced pinned-gap keys present in the stopped
            // conflict (capped at MOST_ITEMS) so summarized conflicts keep
            // pinned-gap provenance in both the tally and "Where the diagram
            // writes them:".
            for key in stopped_gaps.iter().take(MOST_ITEMS) {
                if !names.contains(key) {
                    names.push(key.clone());
                }
            }
            names
        }
        None => named(failure, expanded, &found, &gap_decls)?,
    };
    // An item in words, at its place where `at` gives one, and of which
    // frame; and a frame by its name.
    let item_words = |item: &Item, at: &dyn Fn(usize, usize) -> Option<String>| -> String {
        let own = match &item.kind {
            PartKind::Entry { start, end, .. } => {
                at(*start, *end).map_or_else(|| item.key(), |at| format!("the entry at {at}"))
            }
            _ => item.key(),
        };
        match item.frame {
            Some(f) => format!("{own} of the frame `{}`", drawing.frames[f].name),
            None if drawing.framed() => format!("{own}, of no frame"),
            None => own,
        }
    };
    let frame_words = |frame: &Frame| format!("`{}`", frame.name);
    if names.is_empty() {
        let words = |room: &Room| match declared {
            Some(declared) => room_words(room, declared, &Source::new(text), name, writer),
            None => Ok(None),
        };
        // A stopped conflict of the drawing's parts says its rows by them
        // though none of its items has a place, each entry as its parts
        // name it.
        if let (Failure::Constraint(error), Some(tally)) = (failure, &tally) {
            let unplaced = |item: &Item| item_words(item, &|_, _| None);
            let kept = kept_words(tally, &drawing, writer, &frame_words, &unplaced, 0, &[]);
            let said = constraint(error, None, &error.notes, Some(&kept), None);
            return match asked {
                None => Ok(said),
                Some(asked) => with_room(said, (asked.find)(), None, &words, &limit),
            };
        }
        let mut said = self::text(failure);
        if let Failure::Unproven(error) = failure
            && writer != "script"
            && let Some(note) =
                facing_unpaired_note(error, expanded).or_else(|| diode_note(error, expanded))
        {
            said = format!("{said}\n{note}");
        }
        // A work limit that names nothing placed still says where what a
        // drawing chose is: the note needs no name.
        if let Failure::WorkLimit {
            pass,
            open: Some(open),
            ..
        } = failure
            && let Some(note) = choices_note(*pass, open, writer)
        {
            said = format!("{said}\n{note}");
        }
        return match asked {
            None => Ok(said),
            Some(asked) => with_room(said, (asked.find)(), None, &words, &limit),
        };
    }
    let source = Source::new(text);
    // Each name's place, as `locate` asks it: a decoding's first refusal
    // kept, as the Python raised it, and the name as it is meanwhile.
    let refused: std::cell::RefCell<Option<Raised>> = std::cell::RefCell::new(None);
    let at_of = |named: &str| -> Option<String> {
        let place = found.get(named)?;
        match at(name, &source, place) {
            Ok(at) => Some(at),
            Err(words) => {
                refused.borrow_mut().get_or_insert(words);
                None
            }
        }
    };
    let locate = |named: &str| -> String {
        at_of(named).map_or_else(|| named.to_string(), |at| format!("{named} ({at})"))
    };
    let mut written = String::new();
    let mut gap_cited: HashMap<String, String> = HashMap::new();
    let mut stopped_gap_words: Vec<String> = Vec::new();
    for named in &names {
        if let Some(decl) = gap_decls.get(named) {
            if let Some(place) = statement_for(&decl.gap.source, name, &source, Some(decl.pair)) {
                let quoted = draw_choices::one_line(decoded(&source.text[place.start..place.end])?);
                let loc = at(name, &source, &place)?;
                written.push_str(&shown(
                    name,
                    &source,
                    &place,
                    &format!("{quoted}: {}", decl.what),
                )?);
                gap_cited.insert(named.clone(), format!("by {quoted} ({loc})"));
                if tally.is_some() {
                    stopped_gap_words.push(format!("{quoted} ({loc})"));
                }
            } else {
                gap_cited.insert(named.clone(), format!("at {}", decl.gap.source));
                if tally.is_some() {
                    stopped_gap_words.push(format!("{} at {}", decl.what, decl.gap.source));
                }
            }
        } else {
            let place = &found[named];
            written.push_str(&shown(
                name,
                &source,
                place,
                &format!("{named}: {}", place.what),
            )?);
        }
    }
    // For any remaining site-conflict gaps beyond MOST_ITEMS on a stopped
    // conflict, still populate `gap_cited` so `site_lines` cites them.
    for key in stopped_gaps.iter().skip(MOST_ITEMS) {
        if let Some(decl) = gap_decls.get(key)
            && !gap_cited.contains_key(key)
        {
            if let Some(place) = statement_for(&decl.gap.source, name, &source, Some(decl.pair)) {
                let quoted = draw_choices::one_line(decoded(&source.text[place.start..place.end])?);
                let loc = at(name, &source, &place)?;
                gap_cited.insert(key.clone(), format!("by {quoted} ({loc})"));
            } else {
                gap_cited.insert(key.clone(), format!("at {}", decl.gap.source));
            }
        }
    }
    let cite_gap = |key: &str| gap_cited.get(key).cloned();
    let where_ = (!written.is_empty()).then(|| {
        format!(
            "Where the {writer} writes them:\n{}",
            written.trim_end_matches(is_space)
        )
    });
    let joined = |parts: Vec<String>| parts.join("\n");
    let said = match failure {
        Failure::Constraint(error) => {
            // Of a stopped conflict of the drawing's parts, its rows by them,
            // each item where it stands, and of which frame.
            let entry_at = |start: usize, end: usize| -> Option<String> {
                let place = Place {
                    start,
                    end,
                    what: String::new(),
                    callers: Vec::new(),
                };
                match at(name, &source, &place) {
                    Ok(at) => Some(at),
                    Err(words) => {
                        refused.borrow_mut().get_or_insert(words);
                        None
                    }
                }
            };
            let item = |item: &Item| item_words(item, &entry_at);
            let kept = tally.as_ref().map(|tally| {
                kept_words(
                    tally,
                    &drawing,
                    writer,
                    &frame_words,
                    &item,
                    stopped_gaps.len(),
                    &stopped_gap_words,
                )
            });
            // Located, its notes kept before the places.
            let mut parts = vec![constraint(
                error,
                Some(&locate),
                &[],
                kept.as_deref(),
                Some(&cite_gap),
            )];
            parts.extend(error.notes.iter().cloned());
            parts.extend(where_);
            joined(parts)
        }
        Failure::Unproven(error) => {
            // The lacks' notes first, as the Python made them before the
            // error that they follow, so that a place's refusal is the
            // first that it met.
            let lacks = lacks_notes(error, &locate);
            let mut parts = vec![unproven(error, Some(&locate), Some(&cite_gap))];
            if writer != "script"
                && let Some(note) =
                    facing_unpaired_note(error, expanded).or_else(|| diode_note(error, expanded))
            {
                parts.push(note);
            }
            parts.extend(lacks);
            parts.extend(where_);
            joined(parts)
        }
        Failure::Unanchored(listed) | Failure::BoxDependent(listed) => {
            let variable = |variable: &str| -> String {
                at_of(point_of(variable).0)
                    .map_or_else(|| variable.to_string(), |at| format!("{variable} ({at})"))
            };
            let said = if matches!(failure, Failure::Unanchored(_)) {
                unanchored(listed, Some(&variable))
            } else {
                box_dependent(listed, Some(&variable))
            };
            let mut parts = vec![said];
            parts.extend(where_);
            joined(parts)
        }
        Failure::WorkLimit {
            pass,
            limited,
            open: Some(open),
        } => {
            let mut parts = vec![work_limit(*pass, limited, Some(open))];
            parts.extend(left_open_notes(*pass, open, expanded, &locate, writer));
            parts.extend(where_);
            joined(parts)
        }
        _ => self::text(failure),
    };
    if let Some(words) = refused.borrow_mut().take() {
        return Err(words);
    }
    let Some(asked) = asked else {
        return Ok(said);
    };
    let words = |room: &Room| match declared {
        Some(declared) => room_words(room, declared, &source, name, writer),
        None => Ok(None),
    };
    let said = with_room(said, (asked.find)(), Some(&locate), &words, &limit)?;
    match refused.into_inner() {
        Some(words) => Err(words),
        None => Ok(said),
    }
}
