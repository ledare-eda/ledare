// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the readers of a pool's results share (`stages`): the file of a
//! session's protobuf in its directory, why a result isn't given (`Unread`),
//! the data's, the simulation's or the machine's, an analysis that its
//! session records as failed (`Failed`), a plot's Arrow file opened
//! (`Opened`), a name that is one entry's of a directory
//! (`component`), and a plot in memory as the readers that read one whole
//! take it (`raw_plot_of`).

use std::fmt;

use session_buffa_proto::ledare::sim::FailedAnalysis;
use session_buffa_proto::ledare::sim::failed_analysis::Fate as Recorded;
use waveforms_read::Waveforms;

/// The file of a session's protobuf in its directory (the solve program's
/// `SESSION`).
pub const SESSION: &str = "session.binpb";

/// Why a result isn't given: of the data, a result missing, of another
/// request or that doesn't decode, or what it read back, which a call's
/// extraction records as its refusal, as a Python check's test records a
/// reader's error; of the simulation, an analysis of it that its session
/// records as failed (`Failed`), in ngspice's words, which a call's
/// extraction records as its refusal and after which a search's advance
/// ends the call failed (proposals/done/looks.md, "What reads it"); or of the
/// machine, what the filesystem failed to give, as too many open files or
/// an I/O error, which fails the action, as block.py's `raise_transient`
/// fails dut's, so that Bazel caches no fault of the machine's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    Data(String),
    Failed(String),
    Io(String),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unread::Data(why) | Unread::Failed(why) | Unread::Io(why) => f.write_str(why),
        }
    }
}

/// What became of an analysis that its session records as failed: that
/// ngspice aborted it, or that it followed an abort in the same reading of
/// the circuit, `After`, the abort's plots by their files' names in the
/// session's directory (proposals/done/looks.md, "What the solve program
/// writes").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fate {
    Aborted,
    After { abort: Vec<String> },
}

/// An analysis that its session records as failed: the plots that are its
/// own, by their files' names in the session's directory, as a stage's
/// index names them (`Outputs`), what became of it, ngspice's words of the
/// abort and the tail of the session's log, as a session's result records
/// it (`SessionResult.failed`, proposals/done/looks.md, "The record"). A plot of
/// one is cut short: it holds the rows that ngspice wrote of it, or none,
/// and is marked (`waveforms_write::FAILED_KEY`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    pub plots: Vec<String>,
    pub fate: Fate,
    pub words: String,
    pub log: String,
}

impl Failed {
    /// The analysis that `record`, of a session's result, records as
    /// failed; or why it is none: of no fate, or of no plot.
    pub fn of(record: &FailedAnalysis) -> Result<Failed, String> {
        let fate = match record.fate.as_known() {
            Some(Recorded::ABORTED) => Fate::Aborted,
            Some(Recorded::AFTER) => Fate::After {
                abort: record.abort.clone(),
            },
            Some(Recorded::FATE_UNSPECIFIED) | None => {
                return Err(format!(
                    "a failed analysis of {} has no fate",
                    record.plots.join(", ")
                ));
            }
        };
        if record.plots.is_empty() {
            return Err("a failed analysis of no plot".to_string());
        }
        Ok(Failed {
            plots: record.plots.clone(),
            fate,
            words: record.words.clone(),
            log: record.log.clone(),
        })
    }

    /// Its record, as a session's result holds it (`SessionResult.failed`).
    pub fn record(&self) -> FailedAnalysis {
        let (fate, abort) = match &self.fate {
            Fate::Aborted => (Recorded::ABORTED, Vec::new()),
            Fate::After { abort } => (Recorded::AFTER, abort.clone()),
        };
        FailedAnalysis {
            plots: self.plots.clone(),
            fate: fate.into(),
            abort,
            words: self.words.clone(),
            log: self.log.clone(),
            ..Default::default()
        }
    }

    /// Its error, as a call's records it, in ngspice's words: the abort's,
    /// of an analysis that followed it naming its plots.
    pub fn error(&self) -> String {
        match &self.fate {
            Fate::Aborted => self.words.clone(),
            Fate::After { abort } => format!(
                "it followed an analysis that aborted in the same reading of the circuit, {}: {}",
                abort.join(", "),
                self.words
            ),
        }
    }

    /// Whether it is the analysis whose plot is `file`.
    pub fn holds(&self, file: &str) -> bool {
        self.plots.iter().any(|found| found == file)
    }
}

/// A plot's Arrow file as a reader opens it (`stages::Session::plot`): its plot,
/// or, of a file of no bytes, none, as a raw file of no bytes held no plot
/// for the readers of ngspice's raw plots, each of which says so as it did.
#[derive(Debug)]
pub enum Opened {
    Plot(Waveforms),
    Empty,
}

/// Whether `name` is one entry's of a directory: not empty, `.` or `..`,
/// and without a separator, so that a name that a plan, a request or a
/// caller gives, joined onto a directory, names an entry of it.
pub fn component(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

/// The plot `plot` in memory, as `raw_plot` holds a raw file's plot: its
/// name, whether it is complex, its vectors' names and kinds, and every
/// value of every vector at every point, for the readers that read a plot
/// whole (sign-off's measurements, ledare/signoff/measure/extract.rs).
pub fn raw_plot_of(plot: &Waveforms) -> Result<raw_plot::Plot, String> {
    let columns = plot.columns().len();
    let points = plot.points();
    let mut values = vec![0.0; points * columns];
    for column in 0..columns {
        let series = plot.column(column).map_err(|error| error.0)?;
        let mut point = 0;
        for slice in series.slices() {
            for value in slice {
                values[point * columns + column] = *value;
                point += 1;
            }
        }
    }
    let variables = plot
        .vectors()
        .iter()
        .map(|vector| raw_plot::Variable {
            name: vector.name.clone(),
            kind: vector.kind.clone(),
        })
        .collect();
    Ok(raw_plot::Plot::new(
        plot.plot().to_string(),
        plot.complex(),
        variables,
        points,
        values,
    ))
}
