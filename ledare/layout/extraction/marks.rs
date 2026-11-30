// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The comments that identify an extracted netlist and locate its devices,
//! as extracted_marks.py writes and reads them: the GDS's hash, the problem
//! with its names, each transistor's point and the block's own fill.

/// The first line of an extracted netlist, which says which GDS it is of.
pub const EXTRACTED_FROM: &str = "* ledare: extracted from the GDS with sha256 ";
/// The lines of the problem with an extracted netlist's names.
pub const UNNAMED: &str = "* ledare: not named as the schematic: ";
/// A line per transistor, with a point of its channel.
pub const DEVICE: &str = "* ledare: device ";
/// How many of an extracted netlist's transistors have an nrd or an nrs, as
/// written, other than the wide-contact reading alone gives, of how many,
/// and the most that it adds to a terminal at the models' rsh.
pub const ESTIMATED_SQUARES: &str = "* ledare: estimated squares ";
/// How many squares of the block's own fill the extraction took out, how
/// many areas the block's cells state fill-sensitive, and the fill layers
/// that it leaves open.
pub const OWN_FILL: &str = "* ledare: own fill ";

/// The mark of the block's own fill (the old extracted_marks.py's `own_fill_line`).
#[must_use]
pub fn own_fill_line(squares: usize, stated: u64, opened: &[String]) -> String {
    let left = if opened.is_empty() {
        String::new()
    } else {
        format!(", open {}", opened.join(" "))
    };
    format!("{OWN_FILL}{squares} squares, {stated} stated exclusions{left}\n")
}

/// The lines of the problem with an extracted netlist's names, `words`,
/// each line of them after `UNNAMED`, as `str.splitlines` parts them.
#[must_use]
pub fn unnamed_lines(words: &str) -> String {
    (python_format::splitlines(words).into_iter())
        .map(|line| format!("{UNNAMED}{line}\n"))
        .collect()
}

/// The mark of how many transistors' squares rest on Ledare's estimate
/// (the old extracted_marks.py's `estimated_squares_line`).
#[must_use]
pub fn estimated_squares_line(estimated: usize, total: usize, ohms: f64) -> String {
    format!(
        "{ESTIMATED_SQUARES}{estimated} of {total}, at most {} ohms a terminal\n",
        python_format::format_general(ohms, 6)
    )
}

/// The first line of an extracted netlist, of the GDS's SHA-256, `sha`, in
/// hex (extracted_marks.py's `extracted_from` reads it).
#[must_use]
pub fn extracted_from_line(sha: &str) -> String {
    format!("{EXTRACTED_FROM}{sha}\n")
}

/// The line of a transistor's point, `name` at `(x, y)` in nm
/// (extracted_marks.py's `device_points` reads it).
#[must_use]
pub fn device_line(name: &str, x: i64, y: i64) -> String {
    format!("{DEVICE}{name} at {x} {y}\n")
}

/// Why the extracted netlist `spice` doesn't name its nets as the schematic
/// does, the lines of its marks of the problem after the first line, each
/// without its mark; None where it does (extracted_marks.py's
/// `naming_error`).
#[must_use]
pub fn naming_error(spice: &str) -> Option<String> {
    let problem: Vec<&str> = (python_format::splitlines(spice).into_iter())
        .skip(1)
        .filter_map(|line| line.strip_prefix(UNNAMED))
        .collect();
    (!problem.is_empty()).then(|| problem.join("\n"))
}

/// Why the extracted netlist `spice` has no mirror images to find, as it
/// doesn't name its nets as the schematic does (`naming_error`), in the
/// words in which the symmetry check's readings refuse it
/// (signoff/symmetry/read.py's `naming_problem`); None where it does.
#[must_use]
pub fn naming_problem(spice: &str) -> Option<String> {
    naming_error(spice).map(|problem| {
        format!("The extracted netlist doesn't name its nets as the schematic does: {problem}")
    })
}

#[cfg(test)]
#[path = "marks_tests.rs"]
mod tests;
