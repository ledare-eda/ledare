// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A session's analyses that failed, as the kernel records them in its
//! result (proposals/looks.md, "What the solve program writes"): ngspice's
//! statements bound to the request's sequence of its deck's analyses,
//! command by command ([`bind`]), and what became of each analysis, each
//! capture and each plot of a failed one ([`recorded`]).
//!
//! The pinned ngspice states on its error stream when each analysis starts
//! and how it ended, each raw file that `write` opens, and, where the deck
//! runs `ledare_end` after an analysis's output commands, their end
//! (//third_party/ngspice:analysis_status.patch). The kernel binds those
//! statements to the request's sequence (request.proto,
//! `SessionRequest.analyses`): the analyses start in the sequence's order,
//! each of its command, each ends `completed` or `aborted`, then writes of
//! its own plots alone, then its end; between two analyses, a write of a
//! capture's plot alone, as the capture's own statements go to its log. Where
//! they don't agree the session fails. An analysis that ngspice states
//! aborted is recorded, and what ngspice said from its start to the end of
//! its output commands is its own: its diagnostics, which fail no session.
//! Every analysis after the first that aborted in a reading of the circuit
//! is recorded as having followed it, and so is each capture that the reading
//! keeps after it; a later seed reads the circuit again.

use std::collections::BTreeMap;

use request_rust_proto::ledare::toolbox::ngspice::{Output, SessionRequest};
use session_buffa_proto::ledare::sim::FailedAnalysis;
use session_buffa_proto::ledare::sim::failed_analysis::Fate;
use waveforms_write::{ABORTED, FAILED_AFTER};

use crate::{Outcome, REASON, Stated, error_line, plot_file, stated, unfinished, warning_line};

/// What ngspice 47 says where a `write` finds no vector to write, as of an
/// analysis that aborted before its plot held a point, opening no file
/// (src/frontend/postcoms.c, `com_write`); a warning of each vector that it
/// passed over precedes it ("Warning from checkvalid: vector a is not
/// available or has zero length.").
pub(crate) const NOTHING_WRITTEN: &str = "Error during 'write': no writable vector found.";

/// What ngspice 47 prints last in batch mode where its `sim_status`, its
/// last analysis's, isn't 0, before it exits 1 (src/main.c): its normal exit
/// where the last analysis aborted.
pub(crate) const UNFINISHED_EXIT: &str = "Error: incomplete or empty netlist\n       or no \
     \".plot\", \".print\", or \".fourier\" lines in batch mode;\nno simulations run!\n";

/// What ngspice stated of one of the request's analyses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ran<'a> {
    /// Whether it aborted; else it completed.
    pub aborted: bool,
    /// The deck's files that `write` stated it wrote of its plots.
    pub wrote: Vec<&'a str>,
    /// How many times ngspice said that a `write` had nothing to write
    /// ([`NOTHING_WRITTEN`]), within its output commands.
    pub nothing: usize,
    /// What ngspice said of it from its start to its outcome: each line by
    /// which it reported an error or warned, its reason and its words that
    /// it didn't complete it, each once, where it first said it.
    pub said: Vec<&'a str>,
}

/// ngspice's statements bound to the request's sequence: what it stated of
/// each analysis, in the sequence's order, and of each line of its error
/// stream, whether it lies within an aborted analysis's bounds, from its
/// start to the end of its output commands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bound<'a> {
    pub analyses: Vec<Ran<'a>>,
    pub own: Vec<bool>,
}

/// Where the walk of ngspice's statements is.
enum At {
    /// Between analyses, the next the sequence's at this position.
    Between(usize),
    /// Within the analysis at this position, before its outcome.
    Running(usize),
    /// In its output commands, before their end.
    Output(usize),
}

/// ngspice's statements on its error stream, `errors`, bound to `request`'s
/// sequence of analyses; or, where they don't agree, why, which fails the
/// session. ngspice's other statements, an interruption, a `resume`, a
/// start with no outcome or none, the kernel refuses first (`incomplete`).
pub(crate) fn bind<'a>(errors: &'a str, request: &SessionRequest) -> Result<Bound<'a>, String> {
    let analyses = &request.analyses;
    let named = |at: usize| -> String {
        format!("the request's analysis {at}, its {}", analyses[at].command)
    };
    let own_plot = |at: usize, file: &str| {
        analyses[at]
            .plots
            .iter()
            .any(|plot| request.outputs[*plot as usize].name == file)
    };
    let capture_plot = |file: &str| {
        request
            .captures
            .iter()
            .any(|capture| request.outputs[capture.plot as usize].name == file)
    };
    let mut found = Bound::default();
    let mut at = At::Between(0);
    let mut began = 0;
    for (index, line) in errors.lines().enumerate() {
        found.own.push(false);
        let Some(statement) = stated(line) else {
            match at {
                At::Running(_) => {
                    let ran = found.analyses.last_mut().expect("a running analysis");
                    let of_it = error_line(line)
                        || warning_line(line)
                        || line.trim_start().starts_with(REASON)
                        || unfinished(line);
                    if of_it && !ran.said.contains(&line) {
                        ran.said.push(line);
                    }
                }
                At::Output(_) if line == NOTHING_WRITTEN => {
                    found.analyses.last_mut().expect("an analysis").nothing += 1;
                }
                _ => {}
            }
            continue;
        };
        at = match (at, statement) {
            (
                At::Between(next),
                Stated::Ended {
                    command,
                    resumed: false,
                    outcome: Outcome::Started,
                },
            ) => {
                let Some(expected) = analyses.get(next) else {
                    return Err(format!(
                        "ngspice started {command} after the request's {} analyses",
                        analyses.len()
                    ));
                };
                if expected.command != command {
                    return Err(format!(
                        "ngspice started {command} where {} runs",
                        named(next)
                    ));
                }
                found.analyses.push(Ran::default());
                began = index;
                At::Running(next)
            }
            (At::Between(next), Stated::Wrote(file)) if capture_plot(file) => At::Between(next),
            (At::Between(_), Stated::Wrote(file)) => {
                return Err(format!(
                    "ngspice wrote {file} after the output commands of every analysis before it \
                     ended, and it isn't a capture's plot"
                ));
            }
            (At::Between(_), Stated::End) => {
                return Err("ngspice ended the output commands of no analysis".to_string());
            }
            (
                At::Running(running),
                Stated::Ended {
                    command,
                    resumed: false,
                    outcome: outcome @ (Outcome::Completed | Outcome::Aborted),
                },
            ) if command == analyses[running].command => {
                found.analyses[running].aborted = outcome == Outcome::Aborted;
                At::Output(running)
            }
            (At::Output(running), Stated::Wrote(file)) if own_plot(running, file) => {
                found.analyses[running].wrote.push(file);
                At::Output(running)
            }
            (At::Output(running), Stated::Wrote(file)) => {
                return Err(format!(
                    "ngspice wrote {file} within the output commands of {}, which isn't one of \
                     its plots",
                    named(running)
                ));
            }
            (At::Output(running), Stated::End) => {
                if found.analyses[running].aborted {
                    for own in &mut found.own[began..=index] {
                        *own = true;
                    }
                }
                At::Between(running + 1)
            }
            (At::Running(running) | At::Output(running), _) => {
                return Err(format!(
                    "ngspice stated {line:?} within {}, before the end of its output commands",
                    named(running)
                ));
            }
            (At::Between(_), _) => {
                return Err(format!(
                    "ngspice stated {line:?} between the request's analyses"
                ));
            }
        };
    }
    match at {
        At::Between(next) if next == analyses.len() => Ok(found),
        At::Between(next) => Err(format!(
            "ngspice ran {next} of the request's {} analyses",
            analyses.len()
        )),
        At::Running(running) | At::Output(running) => Err(format!(
            "the output commands of {} don't end",
            named(running)
        )),
    }
}

/// What became of a plot of the request that is a failed analysis's or
/// capture's: its mark (`waveforms_write::ABORTED`, `FAILED_AFTER`); whether
/// ngspice stated that `write` wrote it; and, where it didn't, whether it
/// said, within the analysis's output commands, that it had nothing to
/// write as often as the analysis's plots that it stated no write of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Marked {
    pub mark: &'static str,
    pub stated: bool,
    pub nothing: bool,
}

/// What the session records of its analyses: of each output of the
/// request, by its position, where it is a failed analysis's or capture's
/// plot, what became of it ([`Marked`]); and each failed analysis and
/// capture, in the order in which the deck ran them, a capture after the
/// analyses that precede it in its deck.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Recorded {
    pub marked: Vec<Option<Marked>>,
    pub failed: Vec<FailedAnalysis>,
}

/// The files of `plots`, outputs of `outputs` by their positions, as a
/// stage's index names them: each plot output's `result`.
fn results(outputs: &[Output], plots: &[u32]) -> Vec<String> {
    plots
        .iter()
        .filter_map(|at| plot_file(&outputs[*at as usize]))
        .map(str::to_string)
        .collect()
}

/// What `request`'s session records of its analyses, as `bound` binds
/// ngspice's statements to them ([`Recorded`]), `log` the tail of
/// ngspice's log. The first analysis that ngspice aborted in a reading of
/// the circuit is recorded as aborted, in its words; each analysis after
/// it in that reading, whatever ngspice states of it, and each capture that
/// the reading keeps after it, as having followed it, in its words.
pub(crate) fn recorded(request: &SessionRequest, bound: &Bound<'_>, log: &str) -> Recorded {
    let outputs = &request.outputs;
    let mut found = Recorded {
        marked: vec![None; outputs.len()],
        failed: Vec::new(),
    };
    // Of each reading, the position of the first analysis that aborted in
    // it.
    let mut aborts: BTreeMap<u32, usize> = BTreeMap::new();
    let words = |at: usize| bound.analyses[at].said.join("\n");
    let mut captures = request.captures.iter().peekable();
    let mut capture = |found: &mut Recorded, aborts: &BTreeMap<u32, usize>, before: usize| {
        while let Some(next) = captures.next_if(|next| next.follows as usize <= before) {
            let Some(&abort) = aborts.get(&next.reading) else {
                continue;
            };
            if abort >= next.follows as usize {
                continue;
            }
            found.marked[next.plot as usize] = Some(Marked {
                mark: FAILED_AFTER,
                stated: true,
                nothing: false,
            });
            found.failed.push(FailedAnalysis {
                plots: results(outputs, &[next.plot]),
                fate: Fate::AFTER.into(),
                abort: results(outputs, &request.analyses[abort].plots),
                words: words(abort),
                log: log.to_string(),
                ..Default::default()
            });
        }
    };
    for (at, (analysis, ran)) in request.analyses.iter().zip(&bound.analyses).enumerate() {
        capture(&mut found, &aborts, at);
        let (mark, record) = match aborts.get(&analysis.reading) {
            Some(&abort) => (
                FAILED_AFTER,
                FailedAnalysis {
                    fate: Fate::AFTER.into(),
                    abort: results(outputs, &request.analyses[abort].plots),
                    words: words(abort),
                    ..Default::default()
                },
            ),
            None if ran.aborted => {
                aborts.insert(analysis.reading, at);
                (
                    ABORTED,
                    FailedAnalysis {
                        fate: Fate::ABORTED.into(),
                        words: words(at),
                        ..Default::default()
                    },
                )
            }
            None => continue,
        };
        let unstated = analysis
            .plots
            .iter()
            .filter(|plot| !ran.wrote.contains(&outputs[**plot as usize].name.as_str()))
            .count();
        for plot in &analysis.plots {
            let stated = ran.wrote.contains(&outputs[*plot as usize].name.as_str());
            found.marked[*plot as usize] = Some(Marked {
                mark,
                stated,
                nothing: !stated && ran.nothing == unstated,
            });
        }
        found.failed.push(FailedAnalysis {
            plots: results(outputs, &analysis.plots),
            log: log.to_string(),
            ..record
        });
    }
    capture(&mut found, &aborts, request.analyses.len());
    found
}
