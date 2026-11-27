//! The comments that identify an extracted netlist and locate its devices,
//! as extracted_marks.py writes and reads them: the GDS's hash, the problem
//! with its names, each transistor's point and the block's own fill.

/// The first line of an extracted netlist, which says which GDS it is of.
pub const EXTRACTED_FROM: &str = "* ledare: extracted from the GDS with sha256 ";
/// The lines of the problem with an extracted netlist's names.
pub const UNNAMED: &str = "* ledare: not named as the schematic: ";
/// A line per transistor, with a point of its channel.
pub const DEVICE: &str = "* ledare: device ";
/// How many squares of the block's own fill the extraction took out, how
/// many areas the block's cells state fill-sensitive, and the fill layers
/// that it leaves open.
pub const OWN_FILL: &str = "* ledare: own fill ";

/// The mark of the block's own fill (extracted_marks.py's `own_fill_line`).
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
