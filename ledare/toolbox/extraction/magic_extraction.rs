// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Magic's extraction of a layout, as LVS (toolbox/lvs/lvs.rs) and the
//! extraction with parasitics (extract.rs) each run it: a script of theirs in
//! batch Magic (`eda::run_magic`), and what Magic warned of as it extracted,
//! which it keeps as feedback entries, each a text on a box of the layout,
//! and prints no more of than their number (decisions/signoff.md, "A
//! feedback entry of Magic's extraction fails LVS, ..."). What Magic only
//! prints, and keeps no entry of, isn't read here.

use std::ffi::OsString;
use std::fmt;
use std::path::Path;

use eda::{Failure, ToolError};

#[cfg(test)]
#[path = "magic_extraction_tests.rs"]
mod tests;

/// The file, in the working directory, that Magic saves its feedback in.
const SAVED: &str = "feedback.txt";

/// The warnings that say nothing of the netlist, by Magic's words, which
/// `extract` leaves out, so that no caller judges them:
///
/// - "Could not determine device boundary": the device has no edge on a
///   terminal's, from which Magic measures a width and a length. An N+ diode
///   in the substrate has none, as its other terminal is under it; SKY130's
///   tech file extracts it as a subcircuit, whose width and length Magic
///   looks for although it writes neither, but the diode's area and
///   perimeter, which it measures of the diffusion. A device whose width and
///   length it does write gets nought for both, which LVS's comparison of
///   the sizes fails.
const HARMLESS: [&str; 1] = ["Could not determine device boundary"];

/// What Magic warned of at a place of the layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// Magic's words, on one line.
    pub text: String,
    /// The place's x0, y0, x1 and y1, in nm in the top cell's frame; of a
    /// cell that the layout places more than once, in one of its places, as
    /// Magic extracts each cell once.
    pub box_nm: [i64; 4],
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x0, y0, x1, y1] = self
            .box_nm
            .map(|nm| python_format::format_g(nm as f64 / 1000.0));
        write!(f, "{}, at ({x0}, {y0}) to ({x1}, {y1}) um", self.text)
    }
}

/// What a run of Magic gave (`extract`).
#[derive(Debug)]
pub struct Extracted {
    /// The layout's top cell.
    pub cell: String,
    /// The lines that the script printed for its caller (`eda::MARK`).
    pub lines: Vec<String>,
    /// What Magic warned of, in its order, but the `HARMLESS`.
    pub warnings: Vec<Warning>,
}

/// Runs `script`, which loads the layout of the GDS `gds` (`eda::load_top_cell`)
/// and extracts it, in batch Magic, as `eda::run_magic` runs it.
///
/// # Errors
///
/// `eda::run_magic`'s; the ToolError of a GDS of other than one top cell
/// (`eda::loaded_cell`), and of a script that didn't reach its end, or whose
/// feedback Magic didn't save as it writes it.
pub fn extract(
    magic: &Path,
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
    rc: &str,
    script: &[u8],
    gds: &Path,
    workdir: &Path,
) -> Result<Extracted, Failure> {
    let saved = workdir.join(SAVED);
    // An earlier run's in the working directory, which a script that doesn't
    // reach its end would leave to be read as this one's.
    if let Err(error) = std::fs::remove_file(&saved)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        return Err(Failure::Raised(eda::os_raised(&error, &saved)));
    }
    let mark = eda::MARK;
    // The number of entries, and the micrometres per unit of their boxes.
    let last = format!(
        "\nputs \"{mark} FEEDBACK [feedback count] [cif scale out]\"\nfeedback save {SAVED}\n"
    );
    let script = [script, last.as_bytes()].concat();
    let lines = eda::run_magic(magic, runfiles, pdk_root, rc, &script, workdir)?;
    let cell = eda::loaded_cell(&lines, gds).map_err(Failure::Tool)?;
    let failed = |what: &str| {
        Failure::Tool(ToolError(format!(
            "magic {what} {}; see {}",
            eda::fs_str(gds.as_os_str()),
            eda::fs_str(workdir.join("magic.log").as_os_str())
        )))
    };
    let Some((count, um)) = lines
        .iter()
        .find_map(|line| line.strip_prefix("FEEDBACK "))
        .filter(|_| saved.exists())
        .and_then(|line| line.split_once(' '))
    else {
        return Err(failed("did not extract"));
    };
    let text = eda::read_text(&saved).map_err(Failure::Raised)?;
    let warnings = um
        .parse()
        .ok()
        .and_then(|um| warnings(&text, um))
        .filter(|warnings| count.parse() == Ok(warnings.len()))
        .ok_or_else(|| failed("saved unreadable feedback of its extraction of"))?;
    Ok(Extracted {
        cell,
        lines,
        warnings: warnings
            .into_iter()
            .filter(|warning| !HARMLESS.contains(&warning.text.as_str()))
            .collect(),
    })
}

/// The entries of `text`, a file that Magic's `feedback save` wrote, whose
/// unit is `um` micrometres; None where it isn't as Magic writes one: of each
/// entry, a line `box <x0> <y0> <x1> <y1>` and `feedback add "<text>"`, with a
/// backslash before each quote of the text, which may run over lines, and the
/// style that it is shown in, if it has a name.
fn warnings(text: &str, um: f64) -> Option<Vec<Warning>> {
    let nm = |units: &str| {
        let units: i32 = units.parse().ok()?;
        Some((f64::from(units) * um * 1000.0).round() as i64)
    };
    let mut found = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (corners, after) = rest.strip_prefix("box ")?.split_once('\n')?;
        let corners: Vec<i64> = corners.split(' ').map(nm).collect::<Option<_>>()?;
        let quoted = after.strip_prefix("feedback add \"")?;
        let mut escaped = false;
        let end = quoted.find(|c| {
            let closes = c == '"' && !escaped;
            escaped = c == '\\';
            closes
        })?;
        let words: Vec<&str> = quoted[..end].split_whitespace().collect();
        found.push(Warning {
            text: words.join(" ").replace("\\\"", "\""),
            box_nm: corners.try_into().ok()?,
        });
        rest = quoted[end..].split_once('\n')?.1;
    }
    Some(found)
}
