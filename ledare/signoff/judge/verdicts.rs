// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off judge run in a test's process on a check's fixture report,
//! as a block's sign-off test runs it (`signoff_test.bzl`): by a PDK's real
//! list, so that each item's part of the exceptions file is the list's
//! (decisions/signoff.md, "A sign-off, pool, or matching check's failure
//! names the part of the exceptions file that the PDK's list gives its
//! item"), and by its sign-off
//! tool's configuration filled from the PDK package's estimates, whose
//! hazards' sources the summary names. Each check's verdict tests use it
//! (`signoff_verdict_test`, verdict_test.bzl), which names the list and the
//! configuration of each PDK in the environment (`PDK_LIST_<pdk>`,
//! `SIGNOFF_CONFIG_<pdk>`, their rlocation paths).
//!
//! A run judges the entries that it names alone, the list's others skipped
//! by its filter, each of the test's report, and writes its files, its
//! outputs and its JUnit XML in a directory of the test's own.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::Message;
use exceptions_rust_proto::ledare::{
    CheckExceptions, EffectiveInputs, EstimateReasons, ExtractedEstimateDecline, ExtractedItem,
};
use report_rust_proto::ledare::SignoffReport;

/// An item that a target lists under a check: its name, its `at_most`
/// where it states one, and why.
pub type Item<'a> = (&'a str, Option<f64>, &'a str);

/// What a run of the judge gave.
pub struct Verdict {
    /// Its exit status: 0 where every judged entry passed.
    pub status: i32,
    /// What it printed.
    pub said: String,
    /// Each case of its JUnit XML, by the list's key: "passed", "failure",
    /// "error" or "skipped".
    pub outcomes: BTreeMap<String, &'static str>,
    /// Its undeclared outputs, where it wrote the report as textproto.
    pub outputs: PathBuf,
}

impl Verdict {
    /// What it printed, its words each parted by one space, as a test
    /// reads its words whatever their lines.
    pub fn words(&self) -> String {
        self.said.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The problems that fail the entry `key`, in their order: each line,
    /// its indent taken off, under its heading, "The <key> check fails:"
    /// (reading_tests/files.rs's `print_problems`); none where it passed.
    pub fn problems(&self, key: &str) -> Vec<&str> {
        let heading = format!("The {key} check fails:");
        let mut lines = self.said.lines().skip_while(|line| *line != heading);
        if lines.next().is_none() {
            return Vec::new();
        }
        lines.map_while(|line| line.strip_prefix("  ")).collect()
    }

    /// The outcome of the entry `key`.
    pub fn outcome(&self, key: &str) -> &'static str {
        self.outcomes
            .get(key)
            .unwrap_or_else(|| panic!("no case of {key}:\n{}", self.said))
    }
}

/// A test's runs of the judge on the PDK `pdk`, in a directory of its own.
pub struct Judge {
    dir: PathBuf,
    pdk: String,
    files: Cell<usize>,
}

impl Judge {
    /// The runs of the test `name` on `pdk`, whose list and sign-off tool's
    /// configuration the environment names.
    pub fn new(name: &str, pdk: &str) -> Judge {
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let dir = root.join(format!("signoff_verdicts_{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Judge {
            dir,
            pdk: pdk.to_owned(),
            files: Cell::new(0),
        }
    }

    /// A new path in the test's directory, of the name `stem` and a number.
    fn path(&self, stem: &str) -> PathBuf {
        let n = self.files.get() + 1;
        self.files.set(n);
        self.dir.join(format!("{stem}_{n}"))
    }

    /// `message` written to a new file, and its absolute path, which the
    /// judge reads as it reads an rlocation.
    fn written<M: Message>(&self, stem: &str, message: &M) -> String {
        let path = self.path(stem).with_extension("binpb");
        std::fs::write(&path, message.encode_to_vec()).unwrap();
        path.display().to_string()
    }

    /// The argument of the file of what the target lists under `check`,
    /// `items`, as its extraction writes it.
    pub fn listed(&self, check: &str, items: &[Item<'_>]) -> String {
        let file = self.written(
            check,
            &CheckExceptions {
                check: check.into(),
                items: items
                    .iter()
                    .map(|&(name, at_most, why)| ExtractedItem {
                        name: name.into(),
                        at_most,
                        why: why.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        );
        format!("--listed={check}|{file}")
    }

    /// The argument of the file of what the target takes of the PDK
    /// package's estimates on the PDK, its sign-off reader's: `estimate`
    /// declined, with why.
    pub fn declined(&self, estimate: &str, why: &str) -> String {
        let file = self.written(
            "estimates_signoff",
            &EstimateReasons {
                declined: vec![ExtractedEstimateDecline {
                    estimate: estimate.into(),
                    why: why.into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        format!("--estimates={}|{file}", self.pdk)
    }

    /// The global argument for this target's reason-free `EffectiveInputs`.
    pub fn self_inputs(&self, inputs: &EffectiveInputs) -> String {
        let file = self.written("self_inputs", inputs);
        format!("--self-inputs={file}")
    }

    /// The global argument for a direct child's reason-free `EffectiveInputs`.
    pub fn child_inputs(&self, field: &str, target: &str, inputs: &EffectiveInputs) -> String {
        let file = self.written(&format!("child_inputs_{field}"), inputs);
        format!("--child-inputs={field}|{target}|{file}")
    }

    /// The per-entry argument for a direct child's `SignoffReport`.
    pub fn child_report(&self, field: &str, report: &SignoffReport) -> String {
        let file = self.written(&format!("child_report_{field}"), report);
        format!("--child-report={field}|{file}")
    }

    /// The judge of `report`, of the PDK's list's entries `entries`, each
    /// its key and its arguments beside its report and the configuration.
    pub fn judge(&self, report: &SignoffReport, entries: &[(&str, Vec<String>)]) -> Verdict {
        self.judge_with_global(report, &[], entries)
    }

    /// Like [`judge`], passing extra global arguments (such as `--self-inputs`
    /// and `--child-inputs`) before the first `--entry`.
    pub fn judge_with_global(
        &self,
        report: &SignoffReport,
        global: &[String],
        entries: &[(&str, Vec<String>)],
    ) -> Verdict {
        let report_file = self.written("signoff_report", report);
        let config = runfile_env(&format!("SIGNOFF_CONFIG_{}", self.pdk));
        let keys: Vec<&str> = entries.iter().map(|(key, _)| *key).collect();
        let mut argv = vec![
            format!(
                "--pdk-list={}",
                runfile_env(&format!("PDK_LIST_{}", self.pdk))
            ),
            "--block=//test:block".to_owned(),
            format!("--filter={}", keys.join(",")),
        ];
        argv.extend(global.iter().cloned());
        for (key, arguments) in entries {
            argv.push(format!("--entry={key}"));
            argv.push(format!("--report={report_file}"));
            argv.push(format!("--config={config}"));
            argv.extend(arguments.iter().cloned());
        }
        let outputs = self.path("outputs");
        std::fs::create_dir_all(&outputs).unwrap();
        let xml = self.path("test").with_extension("xml");
        let os: Vec<OsString> = argv.iter().map(OsString::from).collect();
        let ended = with_env(
            &[
                ("TEST_UNDECLARED_OUTPUTS_DIR", Some(outputs.as_os_str())),
                ("XML_OUTPUT_FILE", Some(xml.as_os_str())),
                ("TESTBRIDGE_TEST_ONLY", None),
            ],
            || signoff_judge::run(&os),
        );
        let said = String::from_utf8(ended.stdout).unwrap();
        assert!(
            ended.stderr.is_empty(),
            "the judge raised: {}\n{said}",
            String::from_utf8_lossy(&ended.stderr)
        );
        Verdict {
            status: ended.status,
            outcomes: outcomes(&xml),
            said,
            outputs,
        }
    }

    /// The judge of `report`, of the entry `key` alone, with `arguments`.
    pub fn judge_one(&self, report: &SignoffReport, key: &str, arguments: &[String]) -> Verdict {
        self.judge(report, &[(key, arguments.to_vec())])
    }
}

/// The rlocation path that the environment variable `name` gives.
fn runfile_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("the test names no {name}"))
}

/// `f` run with the environment variables `vars` set, or removed where
/// `None`, and restored after.
fn with_env<T>(vars: &[(&str, Option<&std::ffi::OsStr>)], f: impl FnOnce() -> T) -> T {
    let saved: Vec<(&str, Option<OsString>)> = vars
        .iter()
        .map(|(name, _)| (*name, std::env::var_os(name)))
        .collect();
    // SAFETY: the verdict tests run on one thread (`--test-threads=1`).
    unsafe {
        for (name, value) in vars {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
    let result = f();
    // SAFETY: as above.
    unsafe {
        for (name, value) in saved {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
    result
}

/// Each case of the JUnit XML at `path`, by its name, of its outcome.
fn outcomes(path: &Path) -> BTreeMap<String, &'static str> {
    let xml = std::fs::read_to_string(path).unwrap();
    let doc = roxmltree::Document::parse(&xml).expect("JUnit XML");
    doc.descendants()
        .filter(|node| node.has_tag_name("testcase"))
        .map(|case| {
            let outcome = ["failure", "error", "skipped"]
                .into_iter()
                .find(|tag| case.children().any(|child| child.has_tag_name(*tag)))
                .unwrap_or("passed");
            (case.attribute("name").unwrap().to_owned(), outcome)
        })
        .collect()
}
