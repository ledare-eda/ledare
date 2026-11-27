//! The resistor current test's verdict on its check's report, and its
//! guideline's, the current that the PDK prefers, from the report alone
//! (resistor_currents_reading.py; proposals/layout_in_rust.md, step 16i): its
//! target's opt-out (`judge`, through `pool_reading`), what kept the check
//! from measuring, and each resistor over its figure against what the target
//! lists (`known_problems`); and the report for people (`summary`). A judge's
//! crate (decisions/verification.md, "No action's program contains a test's
//! judging code"), whose binding, `ledare.signoff.resistor_currents.
//! _resistor_currents_reading`, resistor_currents_reading.py gives until the
//! tests' program is Rust (16i-15).
//!
//! The verdict's marks of the report as the target sees it (`Marks`), which
//! the binding gives back for the Python to set on its own message, as the
//! Python's verdict marked it. Every str that the Python gives is its code
//! points, as pool_reading.rs takes it, and so are the words that hold one.

use std::collections::{HashMap, HashSet};

use listing::Bytes;
use pool_reading::{Declared, Known, OptOut, first_upper, sorted};
use python_format::{format_g, format_general};
use resistor_currents_report_rust_proto::ledare::{
    ResistorCurrentFinding as Finding, ResistorCurrentsReport as Report,
};

/// The check's key, and its guideline's.
pub const CHECK: &str = "resistor_currents";
pub const PREFERRED: &str = "preferred_resistor_currents";

/// What the check reads at the declared states and activities.
pub const READS: &str = "its resistors' currents";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "resistor";

/// Each check, for people (`NAMES`), by the code points of its name: None
/// of another, whose KeyError the binding raises.
pub fn name(check: &[u8]) -> Option<&'static str> {
    if check == CHECK.as_bytes() {
        Some("resistor current")
    } else if check == PREFERRED.as_bytes() {
        Some("preferred resistor current")
    } else {
        None
    }
}

/// A check that isn't one of the two, whose KeyError the binding raises,
/// as `NAMES[check]` raised it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotACheck;

/// What a kind of figures is, for people (`KINDS`), by its number;
/// "figures" of another.
pub fn kind(kind: i32) -> &'static str {
    match kind {
        1 => "a limit for a resistor's life",
        2 => "model validity, not a limit for a resistor's life",
        3 => {
            "a preference that the source states without a reason, within the range where its \
             models are valid"
        }
        _ => "figures",
    }
}

/// How the verdict marked the report: why it is unchecked, where the
/// target's opt-out says so, and each listed resistor's entry and its
/// `at_most`, by the index of its finding, each str its code points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub unchecked: Option<Bytes>,
    pub known: KnownMarks,
}

/// Each listed resistor's entry and its `at_most`, by its finding.
pub type KnownMarks = Vec<(usize, Bytes, f64)>;

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

fn per_um(ma_per_um: f64) -> String {
    format!("{} uA/um", format_general(ma_per_um * 1e3, 4))
}

/// A resistor's worst current per um against its figure, for people
/// (`describe`).
pub fn describe(finding: &Finding) -> String {
    let mut text = format!(
        "{}, {} ({} uA in {} um)",
        finding.item,
        per_um(finding.ma_per_um),
        format_general(finding.ma * 1e3, 4),
        format_general(finding.width_um, 4)
    );
    if !finding.unchecked.is_empty() {
        text += &format!(", unchecked: {}", finding.unchecked);
    } else {
        text += &format!(
            ", {} of {}",
            format_general(finding.ratio, 3),
            per_um(finding.limit_ma_per_um)
        );
    }
    if !finding.state.is_empty() {
        text += &format!("; {} at {}", finding.state, finding.condition);
    }
    text
}

/// What `entry.at_most or 0.0` gives: the pin, or 0.0 where there is none
/// or it is nought.
fn at_most_or_zero(at_most: Option<f64>) -> f64 {
    match at_most {
        Some(value) if value != 0.0 => value,
        _ => 0.0,
    }
}

/// What fails `report`, of `check`, by what `known` lists
/// (`known_problems`), and each listed resistor's entry, by its finding,
/// which the verdict marks; `NotACheck` of a check that isn't one of the
/// two, where a problem names it.
pub fn known_problems(
    report: &Report,
    known: &Known,
    check: &[u8],
) -> Result<(Vec<Bytes>, KnownMarks), NotACheck> {
    let mut problems = Vec::new();
    let mut marks = Vec::new();
    let at: HashMap<&[u8], usize> = report
        .resistors
        .iter()
        .enumerate()
        .map(|(k, f)| (f.item.as_bytes(), k))
        .collect();
    for (listed, entry) in sorted(known) {
        let Some(&k) = at.get(listed.as_slice()) else {
            problems.push(cat(&[
                b"known_violations lists ",
                listed,
                format!(
                    ", which the {} check doesn't measure at a DC state in {} on {}",
                    name(check).ok_or(NotACheck)?,
                    report.cell,
                    report.pdk
                )
                .as_bytes(),
            ]));
            continue;
        };
        marks.push((k, entry.why.clone(), at_most_or_zero(entry.at_most)));
        let finding = &report.resistors[k];
        if !finding.unchecked.is_empty() {
            problems.push(cat(&[
                b"known_violations lists ",
                listed,
                format!(", which no figure holds: {}", finding.unchecked).as_bytes(),
            ]));
        } else if !finding.over {
            problems.push(cat(&[
                b"known_violations lists ",
                listed,
                format!(
                    ", which is {} of its figure: remove it from the list",
                    format_general(finding.ratio, 3)
                )
                .as_bytes(),
            ]));
        } else if entry.at_most.is_none_or(|most| finding.ratio > most) {
            problems.push(cat(&[
                listed,
                format!(
                    " is {} of its figure, more than the {} that known_violations accepts: {}",
                    format_general(finding.ratio, 3),
                    format_g(at_most_or_zero(entry.at_most)),
                    describe(finding)
                )
                .as_bytes(),
            ]));
        }
    }
    let names: HashSet<&[u8]> = known.iter().map(|(name, _)| name.as_slice()).collect();
    for finding in &report.resistors {
        if finding.over && !names.contains(finding.item.as_bytes()) {
            problems.push(
                format!(
                    "{} is over its figure, which known_violations doesn't list on {}: {}",
                    finding.item,
                    report.pdk,
                    describe(finding)
                )
                .into_bytes(),
            );
        }
    }
    Ok((problems, marks))
}

/// What fails `report`, which `target`'s action of `check` wrote (`judge`),
/// each problem's words, and how it marked the report; `NotACheck` where
/// `check` isn't one of the two and a problem names it.
pub fn judge(
    report: &Report,
    target: &[u8],
    no_check: &[u8],
    known: &Known,
    check: &[u8],
) -> Result<(Vec<Bytes>, Marks), NotACheck> {
    let listed: Vec<&[u8]> = sorted(known)
        .iter()
        .map(|(name, _)| name.as_slice())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.resistor_count != 0 {
            ""
        } else {
            SUBJECT
        },
        unanswered: report.unanswered,
    };
    let declared = Declared {
        cell: report.cell.clone(),
        declared: report.declared.clone(),
        no_operating_point: report.no_operating_point.clone(),
        no_activity: report.no_activity.clone(),
        pdk: report.pdk.clone(),
        unchecked: report.unchecked.clone(),
    };
    let (verdict, unchecked) =
        pool_reading::opt_out_verdict(&declared, check, READS.as_bytes(), given, &listed);
    let mut marks = Marks {
        unchecked,
        ..Marks::default()
    };
    if let Some(verdict) = verdict {
        return Ok((verdict, marks));
    }
    if !report.error.is_empty() {
        return Ok((vec![report.error.clone().into_bytes()], marks));
    }
    let (problems, known_marks) = known_problems(report, known, check)?;
    marks.known = known_marks;
    Ok((problems, marks))
}

/// What the Python raised where `apply_marks` refuses a mark, its class
/// and words: of a resistor that the report doesn't have, the IndexError of
/// `report.resistors[at]`, or its TypeError past the largest index; of a
/// str that holds a lone surrogate, the UnicodeEncodeError with which the
/// message refuses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raised {
    Index(&'static str),
    Type(&'static str),
    UnicodeEncode(String),
}

impl Raised {
    /// Its class and words, as the last line of Python's traceback gives
    /// them, `<class>: <words>`, the words a str's code points, as every
    /// judge's are. Each is ASCII: CPython quotes a lone surrogate in its
    /// UnicodeEncodeError as an escape, `'\udcff'`.
    pub fn python(&self) -> (&'static str, Bytes) {
        match self {
            Raised::Index(words) => ("IndexError", words.as_bytes().to_vec()),
            Raised::Type(words) => ("TypeError", words.as_bytes().to_vec()),
            Raised::UnicodeEncode(words) => ("UnicodeEncodeError", words.clone().into_bytes()),
        }
    }
}

/// The resistor at `at` of `found`, as `report.resistors[at]` gives it, or
/// what Python's message raises there.
fn finding_at(found: &mut [Finding], at: usize) -> Result<&mut Finding, Raised> {
    if isize::try_from(at).is_err() {
        return Err(Raised::Type("list indices must be integers"));
    }
    found
        .get_mut(at)
        .ok_or(Raised::Index("list index out of range"))
}

/// A mark's str as the message holds it, of the code points that `judge`
/// gives: their text, or, where they hold a lone surrogate (a byte of no
/// code point read as one, as `listing::code_points` reads it), the
/// UnicodeEncodeError with which Python's message refuses that str, of the
/// first run of them, by their positions among its characters.
fn held_text(code: &[u8]) -> Result<String, Raised> {
    if let Ok(text) = std::str::from_utf8(code) {
        return Ok(text.to_string());
    }
    let points = listing::code_points(code);
    let lone = |point: &u32| (0xD800..0xE000).contains(point);
    let start = points.iter().position(lone).unwrap_or(0);
    let run = points[start..]
        .iter()
        .take_while(|p| lone(p))
        .count()
        .max(1);
    Err(Raised::UnicodeEncode(if run == 1 {
        format!(
            "'utf-8' codec can't encode character '\\u{:04x}' in position {start}: surrogates \
             not allowed",
            points.get(start).copied().unwrap_or(0)
        )
    } else {
        format!(
            "'utf-8' codec can't encode characters in position {start}-{}: surrogates not \
             allowed",
            start + run - 1
        )
    }))
}

/// Makes `judge`'s marks, `marks`, on `report`, one at a time, in their
/// order, as resistor_currents_reading.py's `judge` sets them on its
/// message: why it is unchecked, then each listed resistor's entry and its
/// `at_most`; so that a Rust caller of `judge`, as the sign-off table
/// (proposals/signoff_table_in_rust.md, MR 12), holds the report that the
/// Python's verdict leaves. Refused where the Python's assignment raises,
/// with its class and words (`Raised`): a resistor that `report` doesn't
/// have, which no mark of `judge`'s of that report is, and a str that holds
/// a lone surrogate, which no Rust str does. The marks before the refused
/// one stay made, as the Python's left them; nothing of the refused one is.
pub fn apply_marks(report: &mut Report, marks: &Marks) -> Result<(), Raised> {
    if let Some(why) = &marks.unchecked {
        report.unchecked = held_text(why)?;
    }
    for (at, why, at_most) in &marks.known {
        let finding = finding_at(&mut report.resistors, *at)?;
        finding.known = held_text(why)?;
        finding.at_most = *at_most;
    }
    Ok(())
}

/// What `report`, of `check`, says, for people (`summary`); `NotACheck` of
/// a check that isn't one of the two.
pub fn summary(report: &Report, check: &[u8]) -> Result<String, NotACheck> {
    let named = name(check).ok_or(NotACheck)?;
    let head = format!(
        "{}s of {} on {}",
        first_upper(named),
        report.cell,
        report.pdk
    );
    if !report.unchecked.is_empty() {
        return Ok(format!("{head}: unchecked: {}", report.unchecked));
    }
    if !report.error.is_empty() {
        return Ok(format!("{head}: not measured: {}", report.error));
    }
    let source = if report.guideline {
        format!("{}, a guideline", report.source)
    } else {
        report.source.clone()
    };
    let mut lines = vec![format!(
        "{head}, held to {source} ({})",
        kind(report.kind.to_i32())
    )];
    if report.resistors.is_empty() && report.transients.is_empty() {
        lines.push("  No resistors".to_string());
        return Ok(lines.join("\n"));
    }
    let states = if report.states.is_empty() {
        "none, as its spec declares none".to_string()
    } else {
        report.states.join(", ")
    };
    let mut line = format!("  At the DC states, {states}");
    if !report.states.is_empty() {
        line += &format!(", at {}", report.conditions);
    }
    if !report.resistors.is_empty() {
        line += ", each resistor's worst:";
    }
    lines.push(line);
    lines.extend(
        report
            .resistors
            .iter()
            .map(|f| format!("    {}", describe(f))),
    );
    let over: Vec<&Finding> = report.resistors.iter().filter(|f| f.over).collect();
    lines.push(format!(
        "  {} resistor{} over their figures",
        over.len(),
        if over.len() == 1 { "" } else { "s" }
    ));
    for finding in over {
        let accepted = if finding.known.is_empty() {
            String::new()
        } else {
            format!(
                "; known, at most {}: {}",
                format_g(finding.at_most),
                finding.known
            )
        };
        lines.push(format!("    {}{accepted}", describe(finding)));
    }
    if !report.activities.is_empty() {
        lines.push(format!(
            "  Over the activities {}, each resistor's peak:",
            report.activities.join(", ")
        ));
        lines.extend(report.transients.iter().map(|f| {
            format!(
                "    {}, {}; {} at {}",
                f.item,
                per_um(f.ma_per_um),
                f.state,
                f.condition
            )
        }));
        lines.push(format!("    unchecked: {}", report.transients_unchecked));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
#[path = "resistor_currents_reading_tests.rs"]
mod tests;
