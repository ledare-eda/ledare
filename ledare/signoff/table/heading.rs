// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each part's heading and its counts, as table.py writes them
//! (`heading`): how many of its lines are of each of the block's ratings,
//! in the user's order, OK, Unchecked, Not OK, Not followed, then, after a
//! semicolon, how many are Unsupported, each only where a line is of it,
//! and within OK, Not OK and Not followed how many are against Ledare's
//! estimates and how many hold their transients against the block's own
//! figure; and what a line's rating rests on that the heading counts
//! (`_AGAINST`, `_OWN_TRANSIENTS`, `_rests`).

use signoff_table_rust_proto::ledare::signoff::table::{Count, Line, Rating};

#[cfg(test)]
#[path = "heading_tests.rs"]
mod tests;

/// What a line's rating rests on where it is against one of the PDK package's
/// estimates of a check's figure (`_AGAINST`).
pub const AGAINST: &str = "against the PDK package's";

/// What a Voltages line's rating rests on where the block's own figure for
/// a class's transients holds an item of it (`_OWN_TRANSIENTS`).
pub const OWN_TRANSIENTS: &str = "transients against the block's own figure";

/// What a line's rating rests on where the block's own figure holds it in
/// place of an estimate of Ledare's, which the introduction says
/// (`_rests`).
const OWN_FIGURE: &str = "against the block's own figure";

/// A rating as the table writes it.
pub fn rating_words(rating: Rating) -> &'static str {
    match rating {
        Rating::RATING_UNSPECIFIED => "Unlisted",
        Rating::OK => "OK",
        Rating::NOT_OK => "Not OK",
        Rating::NOT_FOLLOWED => "Not followed",
        Rating::UNCHECKED => "Unchecked",
        Rating::UNSUPPORTED => "Unsupported",
        Rating::NOTE => "Note",
    }
}

/// `line` with what the heading and the introduction read of what its
/// rating rests on, from its words, as table.py reads them: whether it is
/// against one of Ledare's estimates (`against_estimate`), holds its
/// transients against the block's own figure (`own_transients`), and rests
/// on an estimate or the block's own figure in its place
/// (`rests_on_figure`, `_rests`).
pub fn marked(line: &mut Line) {
    line.against_estimate = line.resting.contains(AGAINST);
    line.own_transients = line.resting.contains(OWN_TRANSIENTS);
    line.rests_on_figure = line.resting.contains(AGAINST) || line.resting.contains(OWN_FIGURE);
}

/// The counts of `lines` of `ratings`, a rating each where a line is of
/// it, and their words, ", " between them.
fn counted(lines: &[Line], ratings: &[Rating]) -> (String, Vec<Count>) {
    let mut parts = Vec::new();
    let mut counts = Vec::new();
    for &rating in ratings {
        let of: Vec<&Line> = lines.iter().filter(|line| line.rating == rating).collect();
        if of.is_empty() {
            continue;
        }
        let against = of
            .iter()
            .filter(|line| line.resting.contains(AGAINST))
            .count();
        let own = of
            .iter()
            .filter(|line| line.resting.contains(OWN_TRANSIENTS))
            .count();
        let mut resting = Vec::new();
        if against > 0 {
            let s = if against > 1 { "s" } else { "" };
            resting.push(format!("{against} against the PDK package's estimate{s}"));
        }
        if own > 0 {
            resting.push(format!(
                "{own} with transients against the block's own figure"
            ));
        }
        let shown = matches!(rating, Rating::OK | Rating::NOT_OK | Rating::NOT_FOLLOWED);
        let mut part = format!("{} {}", of.len(), rating_words(rating));
        if shown && !resting.is_empty() {
            part = format!("{part} ({})", resting.join(", "));
        }
        parts.push(part);
        let count = |n: usize| i32::try_from(n).expect("a count of lines that fits");
        counts.push(Count {
            rating: rating.into(),
            lines: count(of.len()),
            against_estimates: count(against),
            own_transients: count(own),
            ..Count::default()
        });
    }
    (parts.join(", "), counts)
}

/// A part's counts of its lines, `lines` as `lines` gives them, Unlisted and
/// ungraded `Note` lines left out: its words, "15 OK (2 against Ledare's
/// estimates), 2 Not OK; 3 Unsupported", "" where none (`Part.summary`), and
/// the counts, a rating each, in the heading's order (`Part.counts`). Every
/// count holds how many of its lines are against Ledare's estimates and with
/// transients against the block's own figure; the words say so of OK, Not OK
/// and Not followed alone, as table.py's do.
pub fn summary(lines: &[Line]) -> (String, Vec<Count>) {
    let (rated, mut counts) = counted(
        lines,
        &[
            Rating::OK,
            Rating::UNCHECKED,
            Rating::NOT_OK,
            Rating::NOT_FOLLOWED,
        ],
    );
    let (unsupported, more) = counted(lines, &[Rating::UNSUPPORTED]);
    counts.extend(more);
    let words = [rated, unsupported]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    (words, counts)
}

/// A process's part's heading: "## gf180mcuD rules: 13 OK, 1 Not OK", of
/// `pdk`, its `part` ("rules", "guidelines", "" for none) and its
/// `summary` (`heading`).
pub fn heading(pdk: &str, part: &str, summary: &str) -> String {
    let part = if part.is_empty() {
        String::new()
    } else {
        format!(" {part}")
    };
    let summary = if summary.is_empty() {
        String::new()
    } else {
        format!(": {summary}")
    };
    format!("## {pdk}{part}{summary}")
}
