//! What the tests of the checks that read the electromigration check's pool
//! share of their verdicts (pool_reading.py; proposals/layout_in_rust.md,
//! step 16i): what the target lists for a check (`read`), the verdict on a
//! target's opt-out, the electromigration check's, which each of the others
//! follows (`OPT_OUT`, `opt_out_problem`), and the verdict where the opt-out
//! or the block's want of what the check holds decides it
//! (`opt_out_verdict`). A judge's crate (decisions/verification.md, "No
//! action's program contains a test's judging code"), whose binding,
//! `ledare.signoff._pool_reading`, pool_reading.py gives until the tests'
//! program is Rust (16i-15).
//!
//! The target is the bytes of its argument, as listing.rs takes an
//! argument, and so are the words that name it; every other word is a
//! str, of the report or of the test's code.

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
    pub no_check: &'a str,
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
pub fn declared_problem(
    target: &[u8],
    check: &str,
    reads: &str,
    no_check: &str,
    hooks: &[String],
) -> Bytes {
    let own = check == OPT_OUT;
    let follows = if own {
        String::new()
    } else {
        format!(", which the {check} check follows")
    };
    let reader = if own {
        "the check".to_string()
    } else {
        format!("the {check} check")
    };
    cat(&[
        target,
        format!(
            "'s unchecked names {OPT_OUT} ({}){follows}, but its spec declares {}, at which \
             {reader} reads {reads}: {REMOVE}",
            python_format::repr(no_check),
            hooks.join(", ")
        )
        .as_bytes(),
    ])
}

/// What a target needs where its spec declares nothing and it doesn't opt
/// out: of a spec that refuses DC states and activities, its two reasons,
/// `refused`; of no spec, none.
pub fn undeclared_problem(target: &[u8], check: &str, refused: Option<(&str, &str)>) -> Bytes {
    let why = match refused {
        Some((no_operating_point, no_activity)) => format!(
            "has a spec that declares no DC state and no activity (no_operating_point={}, \
             no_activity={})",
            python_format::repr(no_operating_point),
            python_format::repr(no_activity)
        ),
        None => "has no spec".to_string(),
    };
    let follows = if check == OPT_OUT {
        String::new()
    } else {
        format!(", by the {OPT_OUT} check's opt-out, which the {check} check follows")
    };
    cat(&[
        target,
        format!(
            " {why}, so the {check} check has nothing to read: its target says so, with why, in \
             its exceptions file{follows}: unchecked {{ check: \"{OPT_OUT}\" target: \""
        )
        .as_bytes(),
        named(target),
        b"\" why: \"<why>\" }",
    ])
}

/// The refusal of an entry, `item`, of a block that has none of what the
/// check holds, `absent`.
pub fn absent_problem(item: &[u8], check: &str, cell: &str, absent: &str, pdk: &str) -> Bytes {
    cat(&[
        b"the target lists ",
        item,
        format!(" for {check}, but {cell} has no {absent} on {pdk}: remove it").as_bytes(),
    ])
}

/// The refusal of an entry, `item`, of a check that measures nothing, for
/// the report's reason, `unchecked`.
pub fn unmeasured_problem(item: &[u8], pdk: &str, unchecked: &str) -> Bytes {
    cat(&[
        b"known_violations lists ",
        item,
        format!(", which the check doesn't measure on {pdk}: {unchecked}").as_bytes(),
    ])
}

/// What is wrong with why a target's `unchecked` says that `check` has
/// nothing to read (`opt_out_problem`), at which the check reads `reads`.
pub fn opt_out_problem(
    report: &Declared,
    check: &str,
    reads: &str,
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
                report.no_operating_point.as_str(),
                report.no_activity.as_str(),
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
    check: &str,
    reads: &str,
    given: OptOut<'_>,
    listed: &[&str],
) -> (Option<Vec<Bytes>>, Option<String>) {
    if !given.absent.is_empty() {
        let verdict = listed
            .iter()
            .map(|item| {
                absent_problem(
                    item.as_bytes(),
                    check,
                    &report.cell,
                    given.absent,
                    &report.pdk,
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
    let mut why = report.unchecked.as_str();
    if !given.no_check.is_empty() {
        unchecked = Some(given.no_check.to_string());
        why = given.no_check;
    }
    if !why.is_empty() {
        let verdict = listed
            .iter()
            .map(|item| unmeasured_problem(item.as_bytes(), &report.pdk, why))
            .collect();
        return (Some(verdict), unchecked);
    }
    (None, unchecked)
}

#[cfg(test)]
#[path = "pool_reading_tests.rs"]
mod tests;
