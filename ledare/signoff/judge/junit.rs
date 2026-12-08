// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! JUnit XML writer for Bazel's `XML_OUTPUT_FILE`.
//!
//! Emits a `<testsuites>` document containing one `<testsuite>` with one
//! `<testcase>` per entry of the PDK's list, in list order:
//! - passed (`status="run" result="completed"`);
//! - failed (`status="run" result="completed"` with `<failure>`);
//! - errored (`status="run" result="completed"` with `<error>`);
//! - skipped (`status="notrun" result="skipped"` with `<skipped message="..."/>`).

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use answers_reading::Problem;

/// Outcome of one entry in the JUnit XML report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaseOutcome {
    /// Entry ran and passed.
    Passed,
    /// Entry ran and failed with one or more check problems.
    Failed {
        /// Short summary placed in `<failure message="...">`.
        message: String,
        /// Full diagnostic details placed in the `<failure>` body.
        details: String,
        /// Of a sign-off entry, the problems that fail it, each with its kind
        /// as its judging gave it, whose words `message` and `details` give;
        /// none of another kind of entry, or where the XML alone gives the
        /// case.
        signoff: Vec<Problem>,
    },
    /// Judging the entry raised a runtime error (e.g. corrupt or unreadable
    /// report file).
    Errored {
        /// Error class name (e.g. `FileNotFoundError`, `ValueError`).
        class: String,
        /// Error description placed in `<error message="...">`.
        message: String,
        /// Full diagnostic details placed in the `<error>` body.
        details: String,
    },
    /// Entry was not judged (unimplemented, spec-held, opted out, layout-only
    /// in circuit-only mode, or excluded by `--test_filter`).
    Skipped {
        /// Human-readable skip reason placed in `<skipped message="...">`.
        reason: String,
    },
}

/// One `<testcase>` in the JUnit XML report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// Entry key (`CheckEntry.key`).
    pub name: String,
    /// Elapsed judging time.
    pub duration: Duration,
    /// Judging outcome.
    pub outcome: CaseOutcome,
}

/// One `<testsuite>` in the JUnit XML report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suite {
    /// Suite name (e.g. `//pkg:block (pdk)` or `pdk`).
    pub name: String,
    /// Ordered test cases, one per `PdkList.checks` entry.
    pub cases: Vec<Case>,
}

impl Suite {
    /// Total number of test cases.
    pub fn total(&self) -> usize {
        self.cases.len()
    }

    /// Number of failed cases.
    pub fn failures(&self) -> usize {
        self.cases
            .iter()
            .filter(|c| matches!(c.outcome, CaseOutcome::Failed { .. }))
            .count()
    }

    /// Number of errored cases.
    pub fn errors(&self) -> usize {
        self.cases
            .iter()
            .filter(|c| matches!(c.outcome, CaseOutcome::Errored { .. }))
            .count()
    }

    /// Number of skipped cases.
    pub fn skipped(&self) -> usize {
        self.cases
            .iter()
            .filter(|c| matches!(c.outcome, CaseOutcome::Skipped { .. }))
            .count()
    }

    /// Total duration across all cases.
    pub fn total_duration(&self) -> Duration {
        self.cases
            .iter()
            .fold(Duration::ZERO, |acc, c| acc + c.duration)
    }

    /// Renders this suite as a UTF-8 XML 1.0 JUnit document matching Bazel's
    /// `XML_OUTPUT_FILE` expectations.
    pub fn render_xml(&self) -> String {
        render_suites_xml(std::slice::from_ref(self))
    }

    /// Writes the rendered JUnit XML to `path`, creating parent directories if
    /// needed.
    pub fn write_xml(&self, path: &Path) -> Result<(), std::io::Error> {
        write_suites_xml(std::slice::from_ref(self), path)
    }
}

/// Renders one or more suites as a UTF-8 XML 1.0 JUnit document matching
/// Bazel's `XML_OUTPUT_FILE` expectations, with one `<testsuite>` per suite
/// inside `<testsuites>` and aggregated counts and duration on `<testsuites>`.
pub fn render_suites_xml(suites: &[Suite]) -> String {
    let total: usize = suites.iter().map(Suite::total).sum();
    let failures: usize = suites.iter().map(Suite::failures).sum();
    let errors: usize = suites.iter().map(Suite::errors).sum();
    let skipped: usize = suites.iter().map(Suite::skipped).sum();
    let total_duration = suites
        .iter()
        .fold(Duration::ZERO, |acc, s| acc + s.total_duration());
    let total_time = format_seconds(total_duration);

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        xml,
        "<testsuites tests=\"{total}\" failures=\"{failures}\" errors=\"{errors}\" \
         skipped=\"{skipped}\" disabled=\"0\" time=\"{total_time}\">"
    );

    for suite in suites {
        let s_total = suite.total();
        let s_failures = suite.failures();
        let s_errors = suite.errors();
        let s_skipped = suite.skipped();
        let s_time = format_seconds(suite.total_duration());
        let suite_name = escape_attr(&suite.name);

        let _ = writeln!(
            xml,
            "  <testsuite name=\"{suite_name}\" tests=\"{s_total}\" failures=\"{s_failures}\" \
             errors=\"{s_errors}\" skipped=\"{s_skipped}\" disabled=\"0\" time=\"{s_time}\">"
        );

        for case in &suite.cases {
            let name = escape_attr(&case.name);
            let time = format_seconds(case.duration);
            match &case.outcome {
                CaseOutcome::Passed => {
                    let _ = writeln!(
                        xml,
                        "    <testcase name=\"{name}\" classname=\"{suite_name}\" \
                         status=\"run\" result=\"completed\" time=\"{time}\" />"
                    );
                }
                CaseOutcome::Failed {
                    message, details, ..
                } => {
                    let _ = writeln!(
                        xml,
                        "    <testcase name=\"{name}\" classname=\"{suite_name}\" \
                         status=\"run\" result=\"completed\" time=\"{time}\">"
                    );
                    let _ = writeln!(
                        xml,
                        "      <failure message=\"{}\" type=\"CheckFailure\">{}</failure>",
                        escape_attr(message),
                        escape_text(details)
                    );
                    xml.push_str("    </testcase>\n");
                }
                CaseOutcome::Errored {
                    class,
                    message,
                    details,
                } => {
                    let _ = writeln!(
                        xml,
                        "    <testcase name=\"{name}\" classname=\"{suite_name}\" \
                         status=\"run\" result=\"completed\" time=\"{time}\">"
                    );
                    let _ = writeln!(
                        xml,
                        "      <error message=\"{}\" type=\"{}\">{}</error>",
                        escape_attr(message),
                        escape_attr(class),
                        escape_text(details)
                    );
                    xml.push_str("    </testcase>\n");
                }
                CaseOutcome::Skipped { reason } => {
                    let _ = writeln!(
                        xml,
                        "    <testcase name=\"{name}\" classname=\"{suite_name}\" \
                         status=\"notrun\" result=\"skipped\" time=\"{time}\">"
                    );
                    let _ = writeln!(xml, "      <skipped message=\"{}\" />", escape_attr(reason));
                    xml.push_str("    </testcase>\n");
                }
            }
        }

        xml.push_str("  </testsuite>\n");
    }

    xml.push_str("</testsuites>\n");
    xml
}

/// Writes the rendered multi-suite JUnit XML to `path`, creating parent
/// directories if needed.
pub fn write_suites_xml(suites: &[Suite], path: &Path) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, render_suites_xml(suites))
}

/// Formats `duration` in seconds with three fractional digits.
fn format_seconds(duration: Duration) -> String {
    format!("{:.3}", duration.as_secs_f64())
}

/// Whether `ch` is a legal XML 1.0 character (section 2.2 of the XML 1.0 spec).
fn is_valid_xml_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
    )
}

/// Escapes `text` for use inside an XML double-quoted attribute value.
fn escape_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            ch if is_valid_xml_char(ch) => out.push(ch),
            _ => out.push('\u{FFFD}'),
        }
    }
    out
}

/// Escapes `text` for use as XML element text content.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            ch if is_valid_xml_char(ch) => out.push(ch),
            _ => out.push('\u{FFFD}'),
        }
    }
    out
}
