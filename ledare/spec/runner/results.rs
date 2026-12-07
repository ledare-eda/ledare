// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the readers of a pool's results share (`stages`): the file of a
//! session's protobuf in its directory, why a result isn't given (`Unread`),
//! the data's or the machine's, a plot's Arrow file opened (`Opened`), a
//! name that is one entry's of a directory
//! (`component`), and a plot in memory as the readers that read one whole
//! take it (`raw_plot_of`).

use std::fmt;
use waveforms_read::Waveforms;

/// The file of a session's protobuf in its directory (the solve program's
/// `SESSION`).
pub const SESSION: &str = "session.binpb";

/// Why a result isn't given: of the data, a result missing, of another
/// request or that doesn't decode, or what it read back, which a call's
/// extraction records as its refusal, as a Python check's test records a
/// reader's error; or of the machine, what the filesystem failed to give, as
/// too many open files or an I/O error, which fails the action, as
/// block.py's `raise_transient` fails dut's, so that Bazel caches no fault
/// of the machine's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    Data(String),
    Io(String),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unread::Data(why) | Unread::Io(why) => f.write_str(why),
        }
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
