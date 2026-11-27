//! The diode bias test's verdict on its check's report, from the report alone
//! (diode_bias_reading.py; proposals/layout_in_rust.md, step 16i): its
//! target's opt-out (`judge`, through `pool_reading`), what kept the check
//! from measuring, what is wrong with what the target takes of Ledare's
//! estimate of the figure, each diode held to the block's own figure where
//! it gives one (`as_taken`), and each diode over its figure and each listed
//! entry, which its rule accepts none of (`rule_problems`); and the report
//! for people (`summary`). A judge's crate (decisions/verification.md, "No
//! action's program contains a test's judging code"), whose binding,
//! `ledare.signoff.diode_bias._diode_bias_reading`, diode_bias_reading.py
//! gives until the tests' program is Rust (16i-15).
//!
//! The verdict marks the report as the target sees it, as the Python marked
//! its message: the report here, and its marks (`Marks`), which the binding
//! gives back for the Python's own message. Every str that the Python gives
//! is its code points, as pool_reading.rs takes it, and so are the words
//! that hold one.

use std::collections::HashSet;

use diode_bias_report_rust_proto::ledare::{DiodeBiasReport as Report, DiodeFinding as Finding};
use listing::{Bytes, Dict};
use pool_reading::{Declared, Known, OptOut, first_upper, reads, sorted};
use python_format::format_general;

/// The check's key in `unchecked`.
pub const CHECK: &str = "diode_bias";

/// What the check reads at the declared states and activities.
pub const READS: &str = "its diodes' terminals";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "diode";

/// What the target takes of Ledare's estimates (listing.py's `Taken`):
/// those that it declines, and its own figures, by estimate, then figure,
/// each name the bytes of its argument.
#[derive(Clone, Debug, Default)]
pub struct Taken {
    pub declined: HashSet<Bytes>,
    pub figures: Dict<Dict<f64>>,
}

/// A diode held to the block's own figure: its finding's index, and its
/// limit, ratio and verdict.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub at: usize,
    pub limit_v: f64,
    pub ratio: f64,
    pub over: bool,
}

/// How the verdict marked the report: why it is unchecked, where the
/// target's opt-out says so, and each diode held to the block's figure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub unchecked: Option<Bytes>,
    pub held: Vec<Held>,
}

fn volts(volts: f64) -> String {
    format!("{} V", format_general(volts, 4))
}

/// Where a diode is at its worst (`where`).
pub fn place(finding: &Finding) -> String {
    let mut text = format!("{} at {}", finding.state, finding.condition);
    if let Some(time_s) = finding.time_s {
        text += &format!(", {} ns into its period", format_general(time_s * 1e9, 4));
    }
    text
}

/// A diode's worst against its figure, for people (`describe`).
pub fn describe(finding: &Finding) -> String {
    let mut text = if finding.volts > 0.0 {
        format!(
            "{}, forward-biased by {}",
            finding.item,
            volts(finding.volts)
        )
    } else {
        format!(
            "{}, reverse-biased throughout, by at least {}",
            finding.item,
            volts(finding.volts.abs())
        )
    };
    let mut figure = format!("the forward bias of {}", finding.junction);
    if !finding.estimate.is_empty() {
        figure += &format!(" by {}", finding.estimate);
    }
    if !finding.unchecked.is_empty() {
        text += &format!("; {figure} unchecked: {}", finding.unchecked);
    } else {
        let relation = if finding.over { "over" } else { "within" };
        text += &format!(", {relation} {}, {figure}", volts(finding.limit_v));
    }
    format!("{text}; {}", place(finding))
}

fn ratio(finding: &Finding) -> String {
    if finding.ratio.is_infinite() {
        "∞".to_string()
    } else {
        format_general(finding.ratio, 3)
    }
}

/// `math.isclose(a, b, rel_tol)`, of no absolute tolerance.
fn is_close(a: f64, b: f64, rel_tol: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let diff = (b - a).abs();
    diff <= (rel_tol * b).abs() || diff <= (rel_tol * a).abs()
}

/// `report` as the target takes Ledare's estimate of the figure that held
/// its diodes, `taken`, and what is wrong with what it takes (`as_taken`),
/// each diode held to the block's own figure where it gives one.
pub fn as_taken(report: &mut Report, taken: &Taken) -> (Vec<String>, Vec<Held>) {
    let mut problems: Vec<String> = Vec::new();
    let mut held: Dict<i64> = Dict::new();
    for found in &report.estimated {
        *held.entry(found.estimate.as_bytes(), || 0) += i64::from(found.held);
    }
    for (name, diodes) in &held.items {
        if *diodes != 0 && taken.declined.contains(name) {
            let name = String::from_utf8_lossy(name);
            problems.push(format!(
                "the target declines {name} on {}, which holds {diodes} diode{} to {}'s reverse \
                 bias, a rule that no block declines: give its own figure in estimate_overrides \
                 in its place, with why",
                report.pdk,
                if *diodes == 1 { "" } else { "s" },
                report.rule
            ));
        }
    }
    let mut marks = Vec::new();
    for (at, finding) in report.findings.iter_mut().enumerate() {
        if finding.estimate.is_empty() {
            continue;
        }
        let Some(&figure) = taken
            .figures
            .get(finding.estimate.as_bytes())
            .and_then(|given| given.get(finding.junction.as_bytes()))
        else {
            continue;
        };
        if is_close(figure, finding.limit_v, 1e-9) {
            problems.push(format!(
                "the target gives {}'s own figure of {}, {}, on {}: a block overrides an estimate \
                 with a figure of its own, or takes it",
                finding.estimate,
                python_format::repr(&finding.junction),
                volts(figure),
                report.pdk
            ));
        }
        let value = if finding.volts > 0.0 {
            finding.volts
        } else {
            0.0
        };
        let holds = match signoff_holding::held(&value, figure, &finding.beyond_v) {
            Ok(holds) => holds,
            Err(never) => match never {},
        };
        finding.limit_v = holds.limit;
        finding.ratio = holds.ratio;
        finding.over = holds.over;
        marks.push(Held {
            at,
            limit_v: holds.limit,
            ratio: holds.ratio,
            over: holds.over,
        });
    }
    // Each problem once, in the order first found.
    let mut seen = HashSet::new();
    problems.retain(|p| seen.insert(p.clone()));
    (problems, marks)
}

/// What fails `report` as its rule holds it (`rule_problems`).
pub fn rule_problems(report: &Report, known: &Known) -> Vec<Bytes> {
    let mut problems: Vec<Bytes> = sorted(known)
        .iter()
        .map(|(item, _)| {
            [
                b"the target lists ".as_slice(),
                item,
                format!(" for {CHECK}, a rule whose shortfall no block accepts: remove it")
                    .as_bytes(),
            ]
            .concat()
        })
        .collect();
    for finding in &report.findings {
        if finding.over {
            problems.push(
                format!(
                    "{} is forward-biased beyond its junction's figure, at {} of it, against \
                     {}'s reverse bias on {}, a rule that no block accepts a shortfall of: {}",
                    finding.item,
                    ratio(finding),
                    report.rule,
                    report.pdk,
                    describe(finding)
                )
                .into_bytes(),
            );
        }
    }
    problems
}

/// What fails `report`, which `target`'s action wrote (`judge`), each
/// problem's words, and how it marked the report.
pub fn judge(
    report: &mut Report,
    target: &[u8],
    no_check: &[u8],
    known: &Known,
    taken: &Taken,
) -> (Vec<Bytes>, Marks) {
    let listed: Vec<&[u8]> = sorted(known)
        .iter()
        .map(|(name, _)| name.as_slice())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.diodes != 0 { "" } else { SUBJECT },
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
    let (verdict, unchecked) = pool_reading::opt_out_verdict(
        &declared,
        CHECK.as_bytes(),
        READS.as_bytes(),
        given,
        &listed,
    );
    let mut marks = Marks {
        unchecked,
        ..Marks::default()
    };
    if let Some(verdict) = verdict {
        return (verdict, marks);
    }
    if !report.error.is_empty() {
        return (vec![report.error.clone().into_bytes()], marks);
    }
    let (problems, held) = as_taken(report, taken);
    marks.held = held;
    let mut problems: Vec<Bytes> = problems.into_iter().map(String::into_bytes).collect();
    problems.extend(rule_problems(report, known));
    (problems, marks)
}

/// What the Python raised where `apply_marks` refuses a mark, its class
/// and words: of a diode that the report doesn't have, the IndexError of
/// `report.findings[at]`, or its TypeError past the largest index; of a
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

/// The diode at `at` of `found`, as `report.findings[at]` gives it, or what
/// Python's message raises there.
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
/// order, as diode_bias_reading.py's `judge` sets them on its message: why
/// it is unchecked, then each diode held to the block's own figure, its
/// limit, ratio and verdict; so that a Rust caller of `judge`, as the
/// sign-off table (proposals/signoff_table_in_rust.md, MR 12), holds the
/// report that the Python's verdict leaves. `judge` makes the held marks on
/// its `&mut` report itself, but not why it is unchecked: on that report,
/// this makes the one and makes the others again, as they were; on a copy
/// that `judge` didn't hold, all of them. Refused where the Python's
/// assignment raises, with its class and words (`Raised`): a diode that
/// `report` doesn't have, which no mark of `judge`'s of that report is, and
/// a str that holds a lone surrogate, which no Rust str does. The marks
/// before the refused one stay made, as the Python's left them; nothing of
/// the refused one is.
pub fn apply_marks(report: &mut Report, marks: &Marks) -> Result<(), Raised> {
    if let Some(why) = &marks.unchecked {
        report.unchecked = held_text(why)?;
    }
    for held in &marks.held {
        let finding = finding_at(&mut report.findings, held.at)?;
        finding.limit_v = held.limit_v;
        finding.ratio = held.ratio;
        finding.over = held.over;
    }
    Ok(())
}

/// What `report` says, for people (`summary`).
pub fn summary(report: &Report) -> String {
    let head = format!("Diode bias of {} on {}", report.cell, report.pdk);
    if !report.unchecked.is_empty() {
        return format!("{head}: unchecked: {}", report.unchecked);
    }
    if !report.error.is_empty() {
        return format!("{head}: not measured: {}", report.error);
    }
    let mut lines = vec![format!(
        "{head}, held to {}, {}: each diode's anode at most its junction's forward bias above \
         its cathode, by the voltage check's figures, {}",
        report.rule, report.source, report.figures_source
    )];
    lines.extend(report.estimated.iter().map(|e| {
        format!(
            "  {} of the {} ({}) holds {}, as {}",
            first_upper(&e.firmness),
            e.phrase,
            e.estimate,
            e.figure,
            e.missing
        )
    }));
    if report.diodes == 0 {
        lines.push("  No diode".to_string());
        return lines.join("\n");
    }
    lines.push(format!(
        "  {}, at {}:",
        first_upper(&reads(&report.states, &report.activities)),
        report.conditions
    ));
    lines.extend(
        report
            .findings
            .iter()
            .map(|f| format!("    {}", describe(f))),
    );
    let over: Vec<&Finding> = report.findings.iter().filter(|f| f.over).collect();
    lines.push(format!(
        "  {} diode{} forward-biased",
        over.len(),
        if over.len() == 1 { "" } else { "s" }
    ));
    lines.extend(over.iter().map(|f| format!("    {}", describe(f))));
    lines.join("\n")
}

#[cfg(test)]
#[path = "diode_bias_reading_tests.rs"]
mod tests;
