//! What the tests of the checks that read the electromigration check's pool
//! share of their verdicts (pool_reading.py; proposals/layout_in_rust.md,
//! step 16i): what the target lists for a check (`read`), the verdict on a
//! target's opt-out, the electromigration check's, which each of the others
//! follows (`OPT_OUT`, `opt_out_problem`), and the verdict where the opt-out
//! or the block's want of what the check holds decides it
//! (`opt_out_verdict`). A judge's crate (decisions/verification.md, "No
//! action's program contains a test's judging code"), which the tests'
//! program and the sign-off table link; its binding went with
//! pool_reading.py, which gave it (16i-15j).
//!
//! Every str that a caller gives, the target among them, is its
//! code points, as `str.encode("utf-8", "surrogatepass")` writes them, as
//! listing.rs takes an argument, so that a lone surrogate crosses as the
//! Python held it; and so are the words that hold one.

use listing::{Bytes, Dict, Entry, Failure, Reader};

/// The check whose `unchecked` entry is the opt-out of every check that
/// reads its pool (`OPT_OUT`).
pub const OPT_OUT: &str = "electromigration";

/// What an opt-out's refusal asks of the target's exceptions file.
const REMOVE: &str = "remove it from its exceptions file, or, where the file's other targets \
                      keep it, narrow its entry's `target` to them";

/// `(entries, no_check)` for `check` from extracted `--listed` arguments
/// (`read`): its entries, and why the target's opt-out says that it has
/// nothing to read, "" where it doesn't.
pub fn read<E>(
    arguments: &[&[u8]],
    check: &str,
    file: &mut Reader<'_, E>,
) -> Result<(Dict<Entry>, String), Failure<E>> {
    let (mut entries, unchecked) = listing::listed(arguments, &[check], file)?;
    let found = std::mem::take(
        entries
            .get_mut(check.as_bytes())
            .expect("the check that it reads"),
    );
    let why = unchecked.get(check.as_bytes()).cloned().unwrap_or_default();
    Ok((found, why))
}

/// What a report of a check that reads the pool declares and refuses, of
/// which cell and process, and why the check has nothing to read
/// (`Declared`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declared {
    pub cell: String,
    pub declared: Vec<String>,
    pub no_operating_point: String,
    pub no_activity: String,
    pub pdk: String,
    pub unchecked: String,
}

/// What a test knows beside the report of the target's opt-out: the
/// target's label, why its opt-out says the check has nothing to read, what
/// the block has none of, and whether the PDK answers the hazard unchecked.
#[derive(Clone, Copy, Debug)]
pub struct OptOut<'a> {
    pub target: &'a [u8],
    pub no_check: &'a [u8],
    pub absent: &'a str,
    pub unanswered: bool,
}

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

/// The name by which the target's exceptions file names it, "block" of
/// "//t:block", and "t" of "//t".
fn named(target: &[u8]) -> &[u8] {
    let separator = if target.contains(&b':') { b':' } else { b'/' };
    match target.iter().rposition(|&b| b == separator) {
        Some(at) => &target[at + 1..],
        None => target,
    }
}

/// The refusal of a target's opt-out, `no_check`, where its spec declares
/// `hooks`, at which `check` reads `reads`.
pub fn declared_problem<H: AsRef<[u8]>>(
    target: &[u8],
    check: &[u8],
    reads: &[u8],
    no_check: &[u8],
    hooks: &[H],
) -> Bytes {
    let own = check == OPT_OUT.as_bytes();
    let hooks: Vec<&[u8]> = hooks.iter().map(AsRef::as_ref).collect();
    let follows: Bytes = if own {
        Vec::new()
    } else {
        cat(&[b", which the ", check, b" check follows"])
    };
    let reader: Bytes = if own {
        b"the check".to_vec()
    } else {
        cat(&[b"the ", check, b" check"])
    };
    cat(&[
        target,
        b"'s unchecked names ",
        OPT_OUT.as_bytes(),
        b" (",
        listing::repr(no_check).as_bytes(),
        b")",
        &follows,
        b", but its spec declares ",
        &hooks.join(&b", "[..]),
        b", at which ",
        &reader,
        b" reads ",
        reads,
        b": ",
        REMOVE.as_bytes(),
    ])
}

/// What a target needs where its spec declares nothing and it doesn't opt
/// out: of a spec that refuses DC states and activities, its two reasons,
/// `refused`; of no spec, none.
pub fn undeclared_problem(target: &[u8], check: &[u8], refused: Option<(&[u8], &[u8])>) -> Bytes {
    let why: Bytes = match refused {
        Some((no_operating_point, no_activity)) => cat(&[
            b"has a spec that declares no DC state and no activity (no_operating_point=",
            listing::repr(no_operating_point).as_bytes(),
            b", no_activity=",
            listing::repr(no_activity).as_bytes(),
            b")",
        ]),
        None => b"has no spec".to_vec(),
    };
    let follows: Bytes = if check == OPT_OUT.as_bytes() {
        Vec::new()
    } else {
        cat(&[
            b", by the ",
            OPT_OUT.as_bytes(),
            b" check's opt-out, which the ",
            check,
            b" check follows",
        ])
    };
    cat(&[
        target,
        b" ",
        &why,
        b", so the ",
        check,
        b" check has nothing to read: its target says so, with why, in its exceptions file",
        &follows,
        b": unchecked { check: \"",
        OPT_OUT.as_bytes(),
        b"\" target: \"",
        named(target),
        b"\" why: \"<why>\" }",
    ])
}

/// The refusal of an entry, `item`, of a block that has none of what the
/// check holds, `absent`.
pub fn absent_problem(item: &[u8], check: &[u8], cell: &[u8], absent: &[u8], pdk: &[u8]) -> Bytes {
    cat(&[
        b"the target lists ",
        item,
        b" for ",
        check,
        b", but ",
        cell,
        b" has no ",
        absent,
        b" on ",
        pdk,
        b": remove it",
    ])
}

/// The refusal of an entry, `item`, of a check that measures nothing, for
/// the report's reason, `unchecked`.
pub fn unmeasured_problem(item: &[u8], pdk: &[u8], unchecked: &[u8]) -> Bytes {
    cat(&[
        b"known_violations lists ",
        item,
        b", which the check doesn't measure on ",
        pdk,
        b": ",
        unchecked,
    ])
}

/// What is wrong with why a target's `unchecked` says that `check` has
/// nothing to read (`opt_out_problem`), at which the check reads `reads`.
pub fn opt_out_problem(
    report: &Declared,
    check: &[u8],
    reads: &[u8],
    given: OptOut<'_>,
) -> Option<Bytes> {
    if !given.absent.is_empty() {
        return None;
    }
    let declared = !report.declared.is_empty();
    if declared && !given.no_check.is_empty() {
        return Some(declared_problem(
            given.target,
            check,
            reads,
            given.no_check,
            &report.declared,
        ));
    }
    if !declared && given.no_check.is_empty() && !given.unanswered {
        let refused = (!report.no_operating_point.is_empty() || !report.no_activity.is_empty())
            .then_some((
                report.no_operating_point.as_bytes(),
                report.no_activity.as_bytes(),
            ));
        return Some(undeclared_problem(given.target, check, refused));
    }
    None
}

/// What fails `report` where its target's opt-out or the block's want of
/// what the check holds decides it, whatever was measured
/// (`opt_out_verdict`), each of `listed`, the target's entries for the
/// check, named; and what the report's `unchecked` becomes, the opt-out's
/// reason, where the target opts out, which the test marks it with. None
/// where the check's findings decide it.
pub fn opt_out_verdict(
    report: &Declared,
    check: &[u8],
    reads: &[u8],
    given: OptOut<'_>,
    listed: &[&[u8]],
) -> (Option<Vec<Bytes>>, Option<Bytes>) {
    if !given.absent.is_empty() {
        let verdict = listed
            .iter()
            .map(|item| {
                absent_problem(
                    item,
                    check,
                    report.cell.as_bytes(),
                    given.absent.as_bytes(),
                    report.pdk.as_bytes(),
                )
            })
            .collect();
        return (Some(verdict), None);
    }
    let unanswered = OptOut {
        absent: "",
        ..given
    };
    if let Some(problem) = opt_out_problem(report, check, reads, unanswered) {
        return (Some(vec![problem]), None);
    }
    let mut unchecked = None;
    let mut why = report.unchecked.as_bytes();
    if !given.no_check.is_empty() {
        unchecked = Some(given.no_check.to_vec());
        why = given.no_check;
    }
    if !why.is_empty() {
        let verdict = listed
            .iter()
            .map(|item| unmeasured_problem(item, report.pdk.as_bytes(), why))
            .collect();
        return (Some(verdict), unchecked);
    }
    (None, unchecked)
}

/// A target's entry of `known_violations` for a check, as a test's Python
/// gives it: its reason, the code points of a str, which may hold a lone
/// surrogate, and its pin.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub why: Bytes,
    pub at_most: Option<f64>,
}

/// The target's entries of `known_violations` for a check, by item, each
/// the code points of its name.
pub type Known = [(Bytes, Listed)];

/// `known`'s items in the order of their names, as `sorted` orders them,
/// by their code points.
pub fn sorted(known: &Known) -> Vec<&(Bytes, Listed)> {
    let mut items: Vec<&(Bytes, Listed)> = known.iter().collect();
    items.sort_by_cached_key(|item| listing::code_points(&item.0));
    items
}

/// The characters that Python 3.12's Unicode, 15.0, has no upper case of,
/// and that Rust's, newer, has, by their ranges: Python's `str.upper`
/// leaves them as they are. pool_first_upper_test.py holds the crate's upper
/// case of every code point to the interpreter's, so that an upgrade of
/// either that moves one fails there.
const UNCASED_IN_PYTHON: [(u32, u32); 10] = [
    (0x019B, 0x019B),
    (0x0264, 0x0264),
    (0x1C8A, 0x1C8A),
    (0xA7CD, 0xA7CD),
    (0xA7CF, 0xA7CF),
    (0xA7D3, 0xA7D3),
    (0xA7D5, 0xA7D5),
    (0xA7DB, 0xA7DB),
    (0x10D70, 0x10D85),
    (0x16EBB, 0x16ED3),
];

/// `text` with its first character upper-cased, as `text[:1].upper() +
/// text[1:]` gives it, by Python 3.12's Unicode.
pub fn first_upper(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first)
            if UNCASED_IN_PYTHON
                .iter()
                .any(|&(a, b)| (a..=b).contains(&u32::from(first))) =>
        {
            text.to_string()
        }
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a report reads, at its DC states and over its activities' periods,
/// as the pool checks' summaries say it.
pub fn reads(states: &[String], activities: &[String]) -> String {
    [
        ("at the DC states", states),
        ("over the periods of the activities", activities),
    ]
    .iter()
    .filter(|(_, names)| !names.is_empty())
    .map(|(what, names)| format!("{what} {}", names.join(", ")))
    .collect::<Vec<_>>()
    .join(" and ")
}

#[cfg(test)]
#[path = "pool_reading_tests.rs"]
mod tests;
