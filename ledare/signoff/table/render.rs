//! The table's markdown, of its data alone (`SignoffTable`), as table.py's
//! `render` writes it: a comment that names the binary, the title, the
//! introduction, with its sentences of the estimates and of the block's own
//! transients' figures where a line of any process rests on them, then each
//! process's Rules and, where it has a line, Guidelines, each a heading and
//! a row a line: "| <check>: <rating>[, <resting>] | <result> | <what
//! checked it> |", each cell on one line, its pipes escaped.

use python_format::is_space;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Line, Part, ProcessTable, Rating, SignoffTable,
};

use crate::heading::rating_words;

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;

/// What the table says first (`_INTRO`); it names what is the chip's, which
/// has no line.
pub const INTRO: &str = "What a foundry's sign-off asks of the block, on each of its processes, \
in separate Rules and Guidelines parts, a line per check: what came of it and what checked it, \
from the checks' reports and the PDK's answers to what sign-off checks, with what the block \
accepts, and why. A check is OK where it identified no issue; Not OK where a rule's check \
identified one, also one that the block accepts in its exceptions file; Not followed where a \
guideline's check identified one, including cuts its parameters state remain single and declined \
guidelines, with their reason and exact finding pin in its exceptions file; Unchecked where the \
block leaves it unchecked, as its exceptions file lists, or as it has no layout or no spec, and a \
guideline that only a limit of its spec can hold where the spec states none; and Unsupported \
where Ledare can't check it yet in what the block has, as docs/layout_coverage.md lists. The \
checks that the PDK can't support in what the block has aren't listed, nor what is the chip's: \
pads, ESD, I/O latch-up, the seal ring, fill and density, and die corners, which no block's check \
settles. A check of part of what its line names is rated on that part, but Unchecked where the \
block's BUILD.bazel leaves the rest out, as the spec's tests that it doesn't simulate. Each part's \
heading counts the block's three ratings, then, after a semicolon, the Unsupported lines, each \
where a line is of it. A ratio is the worst value's to the figure that holds it, to two \
significant figures, and names every item at it: the most that the value may be, or, where it \
says at least, the least, below 1 where it falls short.";

/// What the introduction adds where a line is against one of Ledare's
/// estimates, or the block's own figure in its place (`_ESTIMATES_INTRO`).
pub const ESTIMATES_INTRO: &str = "A line against Ledare's estimate, or Ledare's rough estimate, \
is held to a figure that the PDK doesn't publish, which Ledare chose \
(ledare/pdk/<pdk>_estimates.txtpb), and is not the foundry's sign-off; one against the block's \
own figure is held to the figure that its BUILD.bazel gives in the estimate's place; and a \
process's heading counts the lines against Ledare's estimates within OK, Not OK and Not followed.";

/// What it adds where a line rests on the block's own figure for a class's
/// transients (`_OWN_TRANSIENTS_INTRO`).
pub const OWN_TRANSIENTS_INTRO: &str = "A line with transients against the block's own figure \
holds the items of a class of its devices that its activities put past the voltage figures that \
hold them at DC to a peak and a time past those figures in each period that its BUILD.bazel \
gives, with why, in their place: the block's judgment, not the foundry's or the PDK's figure; and \
a process's heading counts those lines within OK and Not OK.";

/// A part's name in its heading.
fn part_words(basis: Basis) -> Result<&'static str, String> {
    match basis {
        Basis::RULE => Ok("rules"),
        Basis::GUIDELINE => Ok("guidelines"),
        Basis::BASIS_UNSPECIFIED => Err("a part without its basis".into()),
    }
}

/// `text` as a cell of a Markdown table (`_cell`): its words, as Python's
/// `str.split` splits them, joined by a space, its pipes escaped.
pub fn cell(text: &str) -> String {
    text.split(is_space)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

/// A line's first column (`_rated`): its check and its rating
/// (`heading::rating_words`), and what its result rests on that the PDK
/// doesn't publish. Refused of a line rated Unlisted, which has no row.
pub fn rated(line: &Line) -> Result<String, String> {
    let rating = line
        .rating
        .as_known()
        .ok_or_else(|| format!("{}'s rating is no rating", line.check))?;
    if rating == Rating::RATING_UNSPECIFIED {
        return Err(format!(
            "{} is rated Unlisted, which has no row",
            line.check
        ));
    }
    let rated = format!("{}: {}", line.check, rating_words(rating));
    Ok(if line.resting.is_empty() {
        rated
    } else {
        format!("{rated}, {}", line.resting)
    })
}

/// A line's row of the table.
pub fn row(line: &Line) -> Result<String, String> {
    Ok(format!(
        "| {} | {} | {} |",
        cell(&rated(line)?),
        cell(&line.result),
        cell(&line.by)
    ))
}

/// A part's heading (`heading::heading`): "## <pdk> <part>", and its
/// counts after a colon where it has any.
pub fn part_heading(pdk: &str, part: &Part) -> Result<String, String> {
    let basis = part
        .basis
        .as_known()
        .ok_or_else(|| format!("{pdk}'s part is of no basis"))?;
    Ok(crate::heading::heading(
        pdk,
        part_words(basis)?,
        &part.summary,
    ))
}

/// The sentences of the table's introduction, in order: `INTRO` always,
/// `ESTIMATES_INTRO` where a line of any process rests on an estimate or the
/// block's own figure in its place, and `OWN_TRANSIENTS_INTRO` where a line
/// rests on the block's own transients' figures.
pub fn introduction(processes: &[ProcessTable]) -> Vec<String> {
    let lines = || {
        processes
            .iter()
            .flat_map(|process| &process.parts)
            .flat_map(|part| &part.lines)
    };
    let mut parts = vec![INTRO.to_string()];
    if lines().any(|line| line.rests_on_figure) {
        parts.push(ESTIMATES_INTRO.to_string());
    }
    if lines().any(|line| line.own_transients) {
        parts.push(OWN_TRANSIENTS_INTRO.to_string());
    }
    parts
}

/// The table's markdown (`render`).
pub fn render(table: &SignoffTable) -> Result<String, String> {
    if table.introduction.is_empty() {
        return Err("a table without its introduction".into());
    }
    let mut out = vec![
        format!("<!-- Rendered by `bazel run {}`. -->", table.target),
        String::new(),
        format!("# Sign-off of {}", table.block),
        String::new(),
        table.introduction.join(" "),
    ];
    for process in &table.processes {
        for part in &process.parts {
            out.push(String::new());
            out.push(part_heading(&process.pdk, part)?);
            out.push(String::new());
            out.push("| Check | Result | What checked it |".to_string());
            out.push("|---|---|---|".to_string());
            for line in &part.lines {
                out.push(row(line)?);
            }
        }
    }
    Ok(out.join("\n") + "\n")
}
