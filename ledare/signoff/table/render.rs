// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table's markdown, of its data alone (`SignoffTable`): a comment that
//! names the binary, the title, the introduction, its parts a blank line
//! apart, with its paragraphs of the estimates and of the block's own
//! transients' figures where a line of any process rests on them, then each
//! process's Rules and, where it has a line, Guidelines, each a heading and
//! a row a line: "| <check>: <rating>[, <resting>] | <result> | <what
//! checked it> |", each cell on one line, its pipes escaped.

use python_format::is_space;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Line, Part, ProcessTable, Rating, SignoffTable, resting, sentence::Of as Says,
};

use crate::heading::rating_words;

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;

/// What the table says first (`INTRO`): what it is, its five ratings in a
/// few words each, a ratio's direction, what isn't listed (what is the
/// chip's has no line) and where the whole account is,
/// docs/writing_a_block.md's "Sign-off tables". A paragraph, the ratings'
/// list and a paragraph, as Markdown; it says only what a reader needs to
/// read a row (the repository owner's decision of 2026-11-28).
pub const INTRO: &str = "A line per check that a foundry's sign-off asks of the block, per process, \
Rules and Guidelines separately:\n\n\
- **OK**: no issue found.\n\
- **Not OK**: a rule's check found one, even one that the block accepts.\n\
- **Not followed**: a guideline's check found one; also a guideline that the block declines, and \
cuts that it states remain single.\n\
- **Unchecked**: the block leaves it out, or lacks its layout, spec or a spec limit.\n\
- **Unsupported**: Ledare can't check it yet (`docs/layout_coverage.md`).\n\n\
A ratio is the worst value's to its figure: above 1 exceeds a maximum, below 1 misses a minimum; \
the row says where a tolerance or the block's own figure still holds it. Not listed: the chip's \
checks, as pads, ESD and the seal ring, and what the PDK can't support in the block. More in `docs/writing_a_block.md`, \"Sign-off tables\".";

/// What the introduction adds where a line is against one of the PDK package's
/// estimates, or the block's own figure in its place (`ESTIMATES_INTRO`):
/// that such a line is not the foundry's sign-off.
pub const ESTIMATES_INTRO: &str = "A line against the PDK package's estimate, rough or not, is \
held to a figure that the PDK package records where the PDK publishes none, and is not the \
foundry's sign-off; one against the block's own figure, to the figure that its exceptions file \
gives in the estimate's place.";

/// What it adds where a line rests on the block's own figure for a class's
/// transients (`OWN_TRANSIENTS_INTRO`): that the figure is the block's
/// judgment.
pub const OWN_TRANSIENTS_INTRO: &str = "A line with transients against the block's own figure \
holds its devices' transients past their DC voltage figures to a peak and a time past them per \
period given by a `transient_figure` entry in its exceptions file, with why: the block's judgment, not the foundry's or the PDK's figure.";

/// What it adds where a line is an ungraded observation (`Rating::NOTE`):
/// that it records information without judging a rule or guideline and is left
/// out of the heading's counts.
pub const NOTE_INTRO: &str = "A line marked **Note** records an ungraded observation (not a pass \
or failure) and is left out of the heading's counts.";

/// What it adds where a line inherits shortfalls from a placed child
/// (`Sentence.inherited`): that inherited lines rest on the children's own
/// sign-offs.
pub const INHERITED_INTRO: &str = "A line that inherits shortfalls from a placed child rests on \
that child's own sign-off; run the block's `_signoff_tree` test to sign off the whole hierarchy.";

/// What it adds where a line rests on extracted wiring that the block's `pex`
/// reduced, as the spec's does (`WIRING`): that the lines of the checks that
/// read sign-off's simulations rest on it too, which don't repeat it.
pub const WIRING_INTRO: &str = "The electromigration, voltage, current, hot carrier, diode and \
high-voltage wells' lines rest on simulations of the same netlist as the spec's after layout, whose line says how \
far its extracted wiring was reduced.";

/// What the clause of a line's says of wiring that a `pex` reduced
/// (`reading::words::reduced_wiring`).
const WIRING: &str = "its extracted wiring ";

/// A part's name in its heading.
fn part_words(basis: Basis) -> Result<&'static str, String> {
    match basis {
        Basis::RULE => Ok("rules"),
        Basis::GUIDELINE => Ok("guidelines"),
        Basis::BASIS_UNSPECIFIED => Err("a part without its basis".into()),
    }
}

/// `text` normalized onto a single line: words split as Python's `str.split`
/// does, joined by one space.
fn one_line(text: &str) -> String {
    text.split(is_space)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` on a single line, as plain text in Markdown, for the `<details>`
/// disclosure. HTML's characters become entities, so that a tag such as
/// `</details>` in a title or reason can't close the disclosure early. The
/// characters that start code spans, emphasis, links and strikethrough get a
/// backslash, so that a reason renders as written and an entity never shows
/// inside a code span. An underscore between two letters or digits can neither
/// open nor close emphasis, so it stays bare, as in the bundled reasons'
/// `known_issues`.
pub(crate) fn disclosure_text(text: &str) -> String {
    let line = one_line(text);
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    for (at, &c) in chars.iter().enumerate() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\\' | '`' | '*' | '[' | ']' | '~' => {
                out.push('\\');
                out.push(c);
            }
            '_' => {
                let inner = at > 0
                    && chars[at - 1].is_alphanumeric()
                    && chars.get(at + 1).is_some_and(|next| next.is_alphanumeric());
                if !inner {
                    out.push('\\');
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// `text` as a cell of a Markdown table (`_cell`): its words, as Python's
/// `str.split` splits them, joined by a space, its pipes escaped.
pub fn cell(text: &str) -> String {
    one_line(text).replace('|', "\\|")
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

/// The parts of the table's introduction, in order: `INTRO` always,
/// `ESTIMATES_INTRO` where a line of any process rests on an estimate or the
/// block's own figure in its place, `OWN_TRANSIENTS_INTRO` where a line
/// rests on the block's own transients' figures, `WIRING_INTRO` where a line
/// rests on reduced wiring, and `NOTE_INTRO` where a line is an ungraded
/// observation (`Rating::NOTE`).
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
    if lines().any(|line| {
        line.rests_on.iter().any(|clause| {
            clause.kind.as_known() == Some(resting::Kind::NETLIST) && clause.words.contains(WIRING)
        })
    }) {
        parts.push(WIRING_INTRO.to_string());
    }
    if lines().any(|line| line.rating.as_known() == Some(Rating::NOTE)) {
        parts.push(NOTE_INTRO.to_string());
    }
    if lines().any(|line| {
        line.sentences
            .iter()
            .any(|sentence| matches!(sentence.of, Some(Says::Inherited(_))))
    }) {
        parts.push(INHERITED_INTRO.to_string());
    }
    parts
}

/// The table's markdown (`render`), its introduction's parts a blank line
/// apart, as each is a paragraph or ends with one.
pub fn render(table: &SignoffTable) -> Result<String, String> {
    if table.introduction.is_empty() {
        return Err("a table without its introduction".into());
    }
    let mut out = vec![
        format!("<!-- Rendered by `bazel run {}`. -->", table.target),
        String::new(),
        format!("# Sign-off of {}", table.block),
        String::new(),
        table.introduction.join("\n\n"),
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
    let with_unimplemented: Vec<&ProcessTable> = table
        .processes
        .iter()
        .filter(|process| !process.unimplemented.is_empty())
        .collect();
    if !with_unimplemented.is_empty() {
        out.push(String::new());
        out.push("<details>".to_string());
        out.push("<summary>Unchecked by the PDK</summary>".to_string());
        for process in with_unimplemented {
            out.push(String::new());
            out.push(format!("### {}", disclosure_text(&process.pdk)));
            out.push(String::new());
            for entry in &process.unimplemented {
                out.push(format!(
                    "- **{}**: {}",
                    disclosure_text(&entry.check),
                    disclosure_text(&entry.reason)
                ));
            }
        }
        out.push(String::new());
        out.push("</details>".to_string());
    }
    Ok(out.join("\n") + "\n")
}
