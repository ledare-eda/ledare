// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The periods of a check's readings that name their plots' rows rather
//! than hold them (readings.proto's `Stored`), as a check's report reads
//! them: of the results directories that its action is given, in the order
//! that the pool's readings action was given them (`Plots`), each period's
//! plot opened through a map of its file, and its times and its series read
//! of the map a record batch at a time (`Period`), a channel's current
//! computed of its columns as the readings action computed it
//! (`channel_current`). A report opens the plots that its readings name and
//! no other, so that it reads no result that the readings action didn't
//! hold to its read-back of the stress; it refuses a plot that differs
//! from what the readings action read before it uses a period of it, in
//! the plot's shape (`shape_of`), the period's rows (`rows_of`) or the
//! first point of a series that it reads (`first_point`), so that readings
//! and results of two builds that differ there are an error and not a
//! figure, where a plot that agrees there and differs at a later sample
//! isn't detected; and a series that it holds whole is the series that the
//! readings action would have written (`Period::cycled`, which the
//! readings' resolver writes in a `Stored`'s place).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Stored, StoredShape, StoredTerminal,
};
use sha2::{Digest, Sha256};
use waveforms_read::{ReadError, Series, Waveforms};

use crate::{Class, Raised, channel_current, wired_current};

/// What a `Stored` holds of `plot`, as the readings action read it
/// (readings.proto's `StoredShape`): its file's length, its points, its
/// columns, and the SHA-256 of its footer.
pub fn shape_of(plot: &Waveforms) -> StoredShape {
    StoredShape {
        length: u64::try_from(plot.file_length()).unwrap_or(u64::MAX),
        points: u64::try_from(plot.points()).unwrap_or(u64::MAX),
        columns: u32::try_from(plot.columns().len()).unwrap_or(u32::MAX),
        footer: Sha256::digest(plot.footer()).to_vec(),
        ..Default::default()
    }
}

/// Where a period's rows are in a plot of `points` points, of a period
/// that names them (readings.proto's `Stored`): `row`, the first row after
/// its start, from which every row to the plot's end is after it, `points`
/// where none is; and `after`, how many rows at or before its start begin
/// the plot, which no row at or before it follows, so that it is the
/// partition point that `interpolated_after` takes of the plot's times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows {
    pub row: usize,
    pub after: usize,
    pub points: usize,
}

/// Where the rows of a period from `start` are among `times`, a plot's
/// time column, read a batch at a time (`Rows`): where the rows whose times
/// are at or before the start are a prefix of the plot, those whose times
/// are after it a suffix, either possibly empty, and every row between the
/// two, if any, has a time that isn't a number (the times [0, NaN, 1, 2] at
/// a start of 0.5); none where they aren't, as where a time decreases to
/// the start or below after one past it, or a time that isn't a number
/// comes before a row at or before the start or after a row after it (the
/// times [0, NaN, 0.2, 1] at a start of 0.5). The one scan of the readings
/// action, which names a period's rows by it, and of a report, which holds
/// a period's row to it. `start` is a number: of one that isn't, every
/// time is between the two and any plot would qualify, which the readings
/// action never asks, as it refuses a period outside its transient first
/// (measure/extract.rs's `stored_rows`).
pub fn rows_of(times: &Series, start: f64) -> Option<Rows> {
    let (mut after, mut row) = (0usize, None);
    let mut at = 0usize;
    for slice in times.slices() {
        for &t in slice {
            if t <= start {
                if after != at {
                    // A row at or before the start after one that isn't.
                    return None;
                }
                after += 1;
            }
            if t > start {
                row.get_or_insert(at);
            } else if row.is_some() {
                // A row that isn't after the start after one that is.
                return None;
            }
            at += 1;
        }
    }
    Some(Rows {
        row: row.unwrap_or(at),
        after,
        points: at,
    })
}

/// The value at `x` of `points` samples, the `i`th at `time(i)` of
/// `value(i)`, given `after`, the partition point of the samples at or
/// before `x`, as NumPy's `interp` is observed to give it (extract.rs's
/// `interpolated`): the one calculation of a period's first point, of a
/// series held whole, of one that the readings action names in its plot's
/// rows and of one that a report holds to it (`first_point`), which reads
/// the samples that it reads alone.
pub fn interpolated_after(
    x: f64,
    after: usize,
    points: usize,
    time: impl Fn(usize) -> f64,
    value: impl Fn(usize) -> f64,
) -> f64 {
    if after == 0 {
        return value(0);
    }
    let j = after - 1;
    if j == points - 1 || time(j) == x {
        return value(j);
    }
    let (left, right) = (value(j), value(j + 1));
    match (left.is_infinite(), right.is_infinite()) {
        (true, false) if !right.is_nan() => left,
        (false, true) if !left.is_nan() => right,
        (true, true) if left == right => left,
        _ => {
            let slope = (right - left) / (time(j + 1) - time(j));
            slope * (x - time(j)) + left
        }
    }
}

/// The rows that a first point of a period of `rows` is interpolated of:
/// the plot's first, or the last at or before the start and the next where
/// there is one.
fn interpolated_rows(rows: Rows) -> [usize; 2] {
    match rows.after {
        0 => [0, 0],
        after => [after - 1, after.min(rows.points - 1)],
    }
}

/// The value at `start` of a series of a plot's rows that `value` gives,
/// row by row, whose times `time` gives, as `period` interpolates it over
/// the plot's whole time column (`interpolated_after`), of `rows`, the
/// period's: the rows that the interpolation reads alone. The one
/// calculation of the first point that the readings action writes and that
/// a report holds it to.
pub fn first_point<E>(
    rows: Rows,
    start: f64,
    time: impl Fn(usize) -> Result<f64, E>,
    value: impl Fn(usize) -> Result<f64, E>,
) -> Result<f64, E> {
    let read = interpolated_rows(rows);
    let mut times = [0.0; 2];
    let mut values = [0.0; 2];
    for (k, &row) in read.iter().enumerate() {
        times[k] = time(row)?;
        values[k] = value(row)?;
    }
    let of = |found: &[f64; 2], i: usize| {
        found[read
            .iter()
            .position(|&row| row == i)
            .expect("a row that it read")]
    };
    Ok(interpolated_after(
        start,
        rows.after,
        rows.points,
        |i| of(&times, i),
        |i| of(&values, i),
    ))
}

/// A period's rows in an opened plot, of a time column and a start, as a
/// report found them (`rows_of`), and the times of the rows that a first
/// point is interpolated of.
#[derive(Clone, Copy, Debug)]
struct Partition {
    rows: Rows,
    times: [f64; 2],
}

impl Partition {
    /// The time of `row`, one of those that a first point is interpolated
    /// of.
    fn time(&self, row: usize) -> f64 {
        if row == interpolated_rows(self.rows)[0] {
            self.times[0]
        } else {
            self.times[1]
        }
    }
}

/// A plot that a report has opened, kept open: its map, its shape as a
/// `Stored` holds it, and the rows of each period's start of each time
/// column that its periods have been held to, found once each.
struct Opened {
    plot: Waveforms,
    shape: StoredShape,
    partitions: RefCell<HashMap<(usize, u64), Option<Partition>>>,
}

impl Opened {
    /// The rows after `start` of the time column `time`, and the times
    /// that a first point is interpolated of; none where they aren't a
    /// range of the plot.
    fn partition(&self, time: usize, start: f64) -> Result<Option<Partition>, Raised> {
        let key = (time, start.to_bits());
        if let Some(found) = self.partitions.borrow().get(&key) {
            return Ok(*found);
        }
        let unread =
            |error: ReadError| refused(format!("a period's times don't read: {}", error.0));
        let times = self.plot.column(time).map_err(unread)?;
        let found = match rows_of(&times, start) {
            None => None,
            Some(rows) if rows.points == 0 => None,
            Some(rows) => {
                let [first, second] = interpolated_rows(rows);
                Some(Partition {
                    rows,
                    times: [
                        self.plot.value(time, first).map_err(unread)?,
                        self.plot.value(time, second).map_err(unread)?,
                    ],
                })
            }
        };
        self.partitions.borrow_mut().insert(key, found);
        Ok(found)
    }
}

/// Each `<set>=<directory>` of `given`, the values of the flag `--<flag>`,
/// by its set, in order: of a pool's results, as Bazel gives a check's
/// action them (`result_directories` in ledare/spec/simulation.bzl), so
/// that a `Stored` names one by its position among them. Refused, in words
/// that name the flag and the value, where one names no set (no `=`, or
/// nothing before it), a set of another form than lower-case letters and
/// digits beginning with a letter, or no directory; and where a set's
/// directories aren't together, one set's given after another's began, as
/// the positions that the readings action gave them would then differ.
pub fn set_directories<S: AsRef<OsStr>>(
    flag: &str,
    given: &[S],
) -> Result<Vec<(String, PathBuf)>, String> {
    let mut found: Vec<(String, PathBuf)> = Vec::with_capacity(given.len());
    for value in given {
        let value = value.as_ref();
        let bytes = value.as_bytes();
        let words = || {
            format!(
                "--{flag}={} isn't <set>=<directory>, a set named by lower-case letters and \
                 digits beginning with a letter",
                ledare_literals::quoted(&value.to_string_lossy())
            )
        };
        let at = bytes.iter().position(|&b| b == b'=').ok_or_else(words)?;
        let (set, directory) = (&bytes[..at], &bytes[at + 1..]);
        let named = set.first().is_some_and(u8::is_ascii_lowercase)
            && set
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        if !named || directory.is_empty() {
            return Err(words());
        }
        let set = String::from_utf8(set.to_vec()).map_err(|_| words())?;
        if found.last().is_some_and(|(last, _)| *last != set)
            && found.iter().any(|(earlier, _)| *earlier == set)
        {
            return Err(format!(
                "--{flag}: the set {set}'s directories aren't together: one is given after \
                 another set's began"
            ));
        }
        found.push((set, PathBuf::from(OsString::from_vec(directory.to_vec()))));
    }
    Ok(found)
}

/// `found`, a check's results directories by set ([`set_directories`]),
/// each of a set that the simulator declares, `declared`, in its order
/// (`--model-set`, of `PdkInfo.simulator.model_sets`): refused, naming the
/// flag and the set, where one isn't, as a `Stored` names a directory by its
/// position alone and would read another set's plot.
pub fn of_declared(
    flag: &str,
    found: Vec<(String, PathBuf)>,
    declared: &[String],
) -> Result<Vec<(String, PathBuf)>, String> {
    if let Some((set, _)) = found.iter().find(|(set, _)| !declared.contains(set)) {
        let sets = if declared.is_empty() {
            "none".to_string()
        } else {
            declared.join(", ")
        };
        return Err(format!(
            "--{flag}: the set {set} isn't one that the simulator declares (--model-set: {sets})"
        ));
    }
    Ok(found)
}

/// The results directories that a check's report is given, of each pool
/// whose plots its readings can name, each pool's a list in the order that
/// the pool's readings action was given them, each set's directories
/// together, in its stages' order, and the sets in the simulator's
/// (`result_directories` in ledare/spec/simulation.bzl), by which a `Stored`
/// names one by its position: the electromigration pool's directories by set
/// (`--simulation-results=<set>=<directory>`); and the plots that it has
/// opened, each kept open, its metadata, its map, its shape and the rows of
/// its periods' starts, none of its values read but where they are asked for.
pub struct Plots {
    pool: Vec<PathBuf>,
    opened: RefCell<HashMap<PathBuf, Rc<Opened>>>,
    peak_opened: Cell<usize>,
}

impl Plots {
    /// No results directory: a period that names a plot is refused.
    pub fn none() -> Plots {
        Plots {
            pool: Vec::new(),
            opened: RefCell::new(HashMap::new()),
            peak_opened: Cell::new(0),
        }
    }

    /// The results directories `pool`, of the pool, each by its set, in the
    /// order that the readings action was given them ([`set_directories`]);
    /// each plot that it opens kept open.
    ///
    /// # Safety
    ///
    /// No file under the directories may be modified or truncated while
    /// what this returns, or anything read of it, lives, as each plot is
    /// read through a map of its file (`Waveforms::open`): a build action's
    /// inputs, which no build changes while the action runs, meet it.
    pub unsafe fn new(pool: Vec<(String, PathBuf)>) -> Plots {
        Plots {
            pool: pool.into_iter().map(|(_, path)| path).collect(),
            opened: RefCell::new(HashMap::new()),
            peak_opened: Cell::new(0),
        }
    }

    /// The directory of the pool's results at the position `results` in its
    /// list.
    fn directory(&self, stored: &Stored) -> Result<&Path, Raised> {
        usize::try_from(stored.results)
            .ok()
            .and_then(|at| self.pool.get(at))
            .map(PathBuf::as_path)
            .ok_or_else(|| {
                refused(format!(
                    "a period names the pool's results' directory {}, of the {} that the check is given",
                    stored.results,
                    self.pool.len()
                ))
            })
    }

    /// The plot that `stored`, a period of the pool's, names: opened, or as
    /// it was opened before, where it is kept; refused, as a fault of the
    /// build's, where the check isn't given its directory or the file isn't
    /// a plot that the reader reads.
    fn plot(&self, stored: &Stored) -> Result<Rc<Opened>, Raised> {
        for name in [&stored.session, &stored.plot] {
            if !component(name) {
                return Err(refused(format!(
                    "a period names {}, which isn't one entry of a directory",
                    ledare_literals::quoted(name)
                )));
            }
        }
        let path = self
            .directory(stored)?
            .join(&stored.session)
            .join(&stored.plot);
        if let Some(found) = self.opened.borrow().get(&path) {
            return Ok(found.clone());
        }
        // SAFETY: `Plots::new`'s contract, of the directories that hold
        // `path`; what this returns is read of `self`, whose contract holds
        // while it lives.
        let plot = unsafe { Waveforms::open(&path) }.map_err(|error| {
            refused(format!(
                "the plot {} of the session {} doesn't read: {}",
                stored.plot, stored.session, error.0
            ))
        })?;
        if plot.complex() {
            return Err(refused(format!(
                "the plot {} of the session {} is complex, where a period's is real",
                stored.plot, stored.session
            )));
        }
        let opened = Rc::new(Opened {
            shape: shape_of(&plot),
            plot,
            partitions: RefCell::new(HashMap::new()),
        });
        let mut opened_map = self.opened.borrow_mut();
        opened_map.insert(path, opened.clone());
        let len = opened_map.len();
        if len > self.peak_opened.get() {
            self.peak_opened.set(len);
        }
        Ok(opened)
    }

    /// The period that `stored`, a period of the pool's, names, its plot
    /// opened (`plot`) and held to the one that the readings action read:
    /// refused, as a fault of the build's, where the plot isn't of the shape
    /// that the readings hold (`shape_of`), or the rows after the period's
    /// start don't begin at its row as the readings action's scan finds
    /// them (`rows_of`), in words that say that the readings and the results
    /// aren't of one build; and where the plot has fewer columns than its
    /// time column, or fewer points than its row. Each series that it reads
    /// is held to its first point (`Period::batches`).
    pub fn period<'s>(&self, stored: &'s Stored) -> Result<Period<'s>, Raised> {
        let opened = self.plot(stored)?;
        let found = &opened.shape;
        let held = stored
            .shape
            .as_option()
            .ok_or_else(|| another(stored, "the readings hold none of its shape".to_string()))?;
        if found.length != held.length {
            return Err(another(
                stored,
                format!(
                    "its file is {} bytes, where the readings hold {}",
                    found.length, held.length
                ),
            ));
        }
        if found.points != held.points {
            return Err(another(
                stored,
                format!(
                    "it has {} points, where the readings hold {}",
                    found.points, held.points
                ),
            ));
        }
        if found.columns != held.columns {
            return Err(another(
                stored,
                format!(
                    "it has {} columns, where the readings hold {}",
                    found.columns, held.columns
                ),
            ));
        }
        if found.footer != held.footer {
            return Err(another(
                stored,
                format!(
                    "its footer's SHA-256 is {}, where the readings hold {}",
                    hex(&found.footer),
                    hex(&held.footer)
                ),
            ));
        }
        let time = named_column(stored, &opened.plot, stored.time)?;
        let row = usize::try_from(stored.row).unwrap_or(usize::MAX);
        if row > opened.plot.points() {
            return Err(refused(format!(
                "a period of the plot {} of the session {} begins at row {}, of its {} points",
                stored.plot,
                stored.session,
                stored.row,
                opened.plot.points()
            )));
        }
        let partition = match opened.partition(time, stored.start)? {
            Some(found) if found.rows.row == row => found,
            Some(found) => {
                return Err(another(
                    stored,
                    format!(
                        "its rows after the period's start, {:?} s, begin at row {}, where the \
                         readings name row {}",
                        stored.start, found.rows.row, stored.row
                    ),
                ));
            }
            None => {
                return Err(another(
                    stored,
                    format!(
                        "its rows after the period's start, {:?} s, aren't a range to its end",
                        stored.start
                    ),
                ));
            }
        };
        Ok(Period {
            opened,
            stored,
            time,
            row,
            partition,
            wires: RefCell::default(),
        })
    }

    /// Drops any cached open mapping for the plot named by `stored`.
    /// Any live [`Period`] still holds its own reference until dropped; a later
    /// call to [`Plots::period`] re-opens the plot if needed.
    pub fn release(&self, stored: &Stored) {
        if !component(&stored.session) || !component(&stored.plot) {
            return;
        }
        let Ok(directory) = self.directory(stored) else {
            return;
        };
        let path = directory.join(&stored.session).join(&stored.plot);
        self.opened.borrow_mut().remove(&path);
    }

    /// Number of plot mappings currently retained in this cache.
    pub fn opened_count(&self) -> usize {
        self.opened.borrow().len()
    }

    /// Peak number of plot mappings retained simultaneously in this cache.
    pub fn peak_opened(&self) -> usize {
        self.peak_opened.get()
    }
}

/// A ValueError of `words`: of a period whose plot the check can't read,
/// which fails its action, as a fault of the build's.
fn refused(words: String) -> Raised {
    Raised::new(Class::ValueError, words)
}

/// The ValueError of a plot that isn't the one that `stored` was read of,
/// as `what` says: of readings and results of two builds.
fn another(stored: &Stored, what: String) -> Raised {
    refused(format!(
        "the plot {} of the session {} isn't the one that the readings were read of: {what}; \
         the readings and the results aren't of one build",
        stored.plot, stored.session
    ))
}

/// Whether `found`, a first point that a report recomputed of the plot,
/// agrees with `held`, the one that the readings hold: the same bits, or
/// both NaN. Of a period whose start falls among samples that aren't
/// numbers, the readings action and the report each compute a NaN, whose
/// sign and payload arithmetic leaves to the code that computes it; a NaN
/// against a number, or two numbers of other bits, is another plot's. It
/// decides only whether a report reads the series: what it reads of it is
/// the readings' first point and the plot's rows, as before.
fn same_first_point(found: f64, held: f64) -> bool {
    found.to_bits() == held.to_bits() || (found.is_nan() && held.is_nan())
}

/// `bytes` in lowercase hexadecimal.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `column`, a column that `stored` names, as an index of `plot`'s:
/// refused where the plot has fewer columns.
fn named_column(stored: &Stored, plot: &Waveforms, column: u32) -> Result<usize, Raised> {
    usize::try_from(column)
        .ok()
        .filter(|&at| at < plot.columns().len())
        .ok_or_else(|| {
            refused(format!(
                "the plot {} of the session {} has {} columns, where a period's recipe names \
                 column {column}",
                stored.plot,
                stored.session,
                plot.columns().len()
            ))
        })
}

/// Whether `name` is one entry's of a directory: not empty, `.` or `..`,
/// and without a separator.
fn component(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

/// `series`' slices, one for each record batch, borrowed from its map.
fn slices(series: &Series) -> Vec<&[f64]> {
    series.slices().collect()
}

/// A period that names its plot's rows, its plot opened and held to the
/// one that the readings action read: its points, its start's and each of
/// the plot's rows' from `row` to its end, read of the map where they are
/// needed.
pub struct Period<'s> {
    opened: Rc<Opened>,
    stored: &'s Stored,
    time: usize,
    row: usize,
    partition: Partition,
    /// The current into each wire that a terminal shares, once computed.
    wires: RefCell<HashMap<usize, Rc<Vec<f64>>>>,
}

/// One side (drain or source) of a signed channel-current recipe: either a
/// column of the plot or the testbench's ground (identically 0 V).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Column(usize),
    Zero,
}

/// The validated recipe of a [`StoredTerminal`].
#[derive(Clone, Debug, PartialEq)]
enum ValidatedKind {
    Zero,
    Column(usize),
    /// Two columns or more, whose sum the series is.
    Sum(Vec<usize>),
    /// The sum of columns, and a part of the current of the `Stored`'s wire of
    /// this place.
    Wired {
        own: Vec<usize>,
        weight: f64,
        wire: usize,
    },
    Signed {
        magnitude: usize,
        drain: Side,
        source: Side,
    },
}

/// A terminal's validated recipe and first point on a [`Period`].
#[derive(Clone, Debug)]
struct ValidatedTerminal {
    kind: ValidatedKind,
    first: f64,
}

/// A channel's current samples for one batch: either a direct slice from the
/// map, or `(magnitude, drain, source)` slices whose sample `k` is
/// `channel_current(drain[k], source[k], magnitude[k])`.
#[derive(Clone, Copy, Debug)]
pub enum ChannelCurrent<'a> {
    Direct(&'a [f64]),
    Signed {
        magnitude: &'a [f64],
        drain: &'a [f64],
        source: &'a [f64],
    },
}

impl ChannelCurrent<'_> {
    /// Sample `k` of this channel's current.
    #[inline]
    pub fn at(&self, k: usize) -> f64 {
        match self {
            ChannelCurrent::Direct(values) => values[k],
            ChannelCurrent::Signed {
                magnitude,
                drain,
                source,
            } => channel_current(drain[k], source[k], magnitude[k]),
        }
    }
}

/// A terminal's columns, borrowed from the map from the period's row:
/// identically zero (ground), one column, or a channel's current's magnitude
/// and drain/source sides (each either a column or ground).
enum Columns {
    Zero,
    One(Series),
    Sum(Vec<Series>),
    /// Its values at the period's rows, but its start's.
    Whole(Vec<f64>),
    Signed {
        magnitude: Series,
        drain: Option<Series>,
        source: Option<Series>,
    },
}

impl Period<'_> {
    /// Its points: its start's, and each row's from its row on.
    pub fn points(&self) -> usize {
        1 + self.opened.plot.points() - self.row
    }

    /// The `Stored` that names it.
    pub fn stored(&self) -> &Stored {
        self.stored
    }

    /// Its plot's column `column` from its row, borrowed from the map.
    fn column(&self, column: usize) -> Result<Series, Raised> {
        self.opened
            .plot
            .column_from(column, self.row)
            .map_err(|error| refused(format!("a period's column doesn't read: {}", error.0)))
    }

    /// The columns of the `at`th wire that it names: its port's, and its
    /// units'.
    fn wire_columns(&self, at: usize) -> Result<(Option<usize>, Vec<usize>), Raised> {
        let wire = self.stored.wires.get(at).ok_or_else(|| {
            refused(format!(
                "the plot {} of the session {} has no wire {at}",
                self.stored.plot, self.stored.session
            ))
        })?;
        let plot = &self.opened.plot;
        let column = |&column: &u32| named_column(self.stored, plot, column);
        let port = match wire.port.as_slice() {
            [] => None,
            [port] => Some(column(port)?),
            _ => return Err(refused(format!("the wire {at} has several ports"))),
        };
        let taken = wire.taken.iter().map(column).collect::<Result<_, _>>()?;
        Ok((port, taken))
    }

    /// The sum of the columns `own` and `weight` of the current into the
    /// `wire`th wire, at each of its rows but its start (`wired_current`).
    fn wired(&self, own: &[usize], weight: f64, wire: usize) -> Result<Vec<f64>, Raised> {
        let wire = self.wire(wire)?;
        let mut series: Vec<f64> = wire.iter().map(|wire| weight * wire).collect();
        for &column in own {
            self.feed(column, 1.0, &mut series)?;
        }
        Ok(series)
    }

    /// Adds `sign` times `column`'s value at each of its rows to `series`.
    fn feed(&self, column: usize, sign: f64, series: &mut [f64]) -> Result<(), Raised> {
        let mut row = 0;
        for rows in self.column(column)?.slices() {
            for (sum, value) in series[row..].iter_mut().zip(rows) {
                *sum += sign * value;
            }
            row += rows.len();
        }
        Ok(())
    }

    /// The current into the `at`th wire at each of its rows but its start,
    /// computed once.
    fn wire(&self, at: usize) -> Result<Rc<Vec<f64>>, Raised> {
        if let Some(found) = self.wires.borrow().get(&at) {
            return Ok(Rc::clone(found));
        }
        let (port, taken) = self.wire_columns(at)?;
        let mut series = vec![0.0; self.points() - 1];
        if let Some(port) = port {
            self.feed(port, 1.0, &mut series)?;
        }
        for column in taken {
            self.feed(column, -1.0, &mut series)?;
        }
        let series = Rc::new(series);
        self.wires.borrow_mut().insert(at, Rc::clone(&series));
        Ok(series)
    }

    /// Validates `terminal`'s column indices and its interpolated first point
    /// against the plot without slicing every batch.
    fn validate_terminal(&self, terminal: &StoredTerminal) -> Result<ValidatedTerminal, Raised> {
        let start = self.stored.start;
        if terminal.zero {
            if terminal.signed.is_set() {
                return Err(refused(format!(
                    "terminal {} of the plot {} of the session {} is marked both zero and signed",
                    terminal.name, self.stored.plot, self.stored.session
                )));
            }
            if !same_first_point(0.0, terminal.first) {
                return Err(another(
                    self.stored,
                    format!(
                        "terminal {}'s series is 0.0 at the period's start, {start:?} s, where \
                         the readings hold {:?}",
                        terminal.name, terminal.first
                    ),
                ));
            }
            return Ok(ValidatedTerminal {
                kind: ValidatedKind::Zero,
                first: terminal.first,
            });
        }
        let plot = &self.opened.plot;
        let magnitude = named_column(self.stored, plot, terminal.column)?;
        let added = terminal
            .added
            .iter()
            .map(|&column| named_column(self.stored, plot, column))
            .collect::<Result<Vec<usize>, Raised>>()?;
        if !added.is_empty() && terminal.signed.is_set() {
            return Err(refused(format!(
                "terminal {} of the plot {} of the session {} is marked both a sum and signed",
                terminal.name, self.stored.plot, self.stored.session
            )));
        }
        let signed = match terminal.signed.as_option() {
            None => None,
            Some(signed) => {
                let drain = if signed.drain_zero {
                    Side::Zero
                } else {
                    Side::Column(named_column(self.stored, plot, signed.drain)?)
                };
                let source = if signed.source_zero {
                    Side::Zero
                } else {
                    Side::Column(named_column(self.stored, plot, signed.source)?)
                };
                Some((drain, source))
            }
        };
        let share = match terminal.wire.as_option() {
            None => None,
            Some(share) => {
                let at = usize::try_from(share.wire).unwrap_or(usize::MAX);
                let (port, taken) = self.wire_columns(at)?;
                Some((at, share.weight, port, taken))
            }
        };
        if share.is_some() && terminal.signed.is_set() {
            return Err(refused(format!(
                "terminal {} of the plot {} of the session {} is marked both a wire's and signed",
                terminal.name, self.stored.plot, self.stored.session
            )));
        }
        // The recipe's columns at the rows that the first point is
        // interpolated of, each batch that holds them read directly.
        let read = interpolated_rows(self.partition.rows);
        let mut columns = Vec::with_capacity(3);
        columns.push(magnitude);
        columns.extend(&added);
        let port_slot = columns.len();
        if let Some((_, _, port, taken)) = &share {
            columns.extend(port);
            columns.extend(taken);
        }
        let mut drain_slot = None;
        let mut source_slot = None;
        if let Some((drain, source)) = signed {
            if let Side::Column(col) = drain {
                drain_slot = Some(columns.len());
                columns.push(col);
            }
            if let Side::Column(col) = source {
                source_slot = Some(columns.len());
                columns.push(col);
            }
        }
        let at = plot
            .values(&columns, &read)
            .map_err(|error| refused(format!("a period's column doesn't read: {}", error.0)))?;
        let value = |row: usize| -> Result<f64, Raised> {
            let k = usize::from(row != read[0]);
            Ok(match signed {
                None if share.is_some() => {
                    let (_, weight, port, taken) = share.as_ref().expect("a share");
                    let taken_slot = port_slot + usize::from(port.is_some());
                    wired_current(
                        (0..=added.len()).map(|slot| at[slot][k]),
                        *weight,
                        port.map(|_| at[port_slot][k]),
                        (taken_slot..taken_slot + taken.len()).map(|slot| at[slot][k]),
                    )
                }
                None => (1..=added.len()).fold(at[0][k], |sum, slot| sum + at[slot][k]),
                Some(_) => {
                    let d = drain_slot.map_or(0.0, |slot| at[slot][k]);
                    let s = source_slot.map_or(0.0, |slot| at[slot][k]);
                    channel_current(d, s, at[0][k])
                }
            })
        };
        let found = first_point(
            self.partition.rows,
            start,
            |row| Ok(self.partition.time(row)),
            value,
        )?;
        if !same_first_point(found, terminal.first) {
            return Err(another(
                self.stored,
                format!(
                    "terminal {}'s series is {found:?} at the period's start, {start:?} s, where \
                     the readings hold {:?}",
                    terminal.name, terminal.first
                ),
            ));
        }
        let kind = match signed {
            None if share.is_some() => {
                let (wire, weight, ..) = share.expect("a share");
                let mut own = vec![magnitude];
                own.extend(added);
                ValidatedKind::Wired { own, weight, wire }
            }
            None if added.is_empty() => ValidatedKind::Column(magnitude),
            None => {
                let mut columns = vec![magnitude];
                columns.extend(added);
                ValidatedKind::Sum(columns)
            }
            Some((drain, source)) => ValidatedKind::Signed {
                magnitude,
                drain,
                source,
            },
        };
        Ok(ValidatedTerminal {
            kind,
            first: terminal.first,
        })
    }

    /// `terminal`'s columns from its row, held to the readings first: each
    /// column that its recipe names one of the plot's, and its value at the
    /// period's start, interpolated of the plot as the readings action
    /// interpolated it (`first_point`), its first point, the same bits or
    /// both NaN (`same_first_point`).
    fn columns(&self, terminal: &StoredTerminal) -> Result<Columns, Raised> {
        let validated = self.validate_terminal(terminal)?;
        Ok(match validated.kind {
            ValidatedKind::Zero => Columns::Zero,
            ValidatedKind::Column(column) => Columns::One(self.column(column)?),
            ValidatedKind::Sum(columns) => Columns::Sum(
                columns
                    .into_iter()
                    .map(|column| self.column(column))
                    .collect::<Result<_, _>>()?,
            ),
            ValidatedKind::Wired { own, weight, wire } => {
                Columns::Whole(self.wired(&own, weight, wire)?)
            }
            ValidatedKind::Signed {
                magnitude,
                drain,
                source,
            } => Columns::Signed {
                magnitude: self.column(magnitude)?,
                drain: match drain {
                    Side::Column(col) => Some(self.column(col)?),
                    Side::Zero => None,
                },
                source: match source {
                    Side::Column(col) => Some(self.column(col)?),
                    Side::Zero => None,
                },
            },
        })
    }

    /// Streams `(current, drain, source)` channel triples for `channels` in
    /// batch-major order: validates every terminal against the plot and its
    /// first point up front, emits the start point for each channel, and then
    /// for each record batch from the period's row slices `time` once and
    /// streams every channel's batch slices directly from the map without
    /// allocating per-batch current buffers.
    pub fn stream_channels<E: From<Raised>>(
        &self,
        channels: &[(&StoredTerminal, &StoredTerminal, &StoredTerminal)],
        each: impl FnMut(usize, &[f64], ChannelCurrent<'_>, &[f64], &[f64]) -> Result<(), E>,
    ) -> Result<(), E> {
        if let Some((_, err)) = self.stream_channels_prefix(channels, each)? {
            return Err(err.into());
        }
        Ok(())
    }

    /// Like [`Period::stream_channels`], but if channel `bad_idx` fails
    /// terminal validation, streams all strictly earlier valid channels
    /// `0..bad_idx` through the period first and then returns
    /// `Ok(Some((bad_idx, err)))`. This allows session-first callers to
    /// preserve exact device-order error precedence across periods.
    pub fn stream_channels_prefix<E: From<Raised>>(
        &self,
        channels: &[(&StoredTerminal, &StoredTerminal, &StoredTerminal)],
        mut each: impl FnMut(usize, &[f64], ChannelCurrent<'_>, &[f64], &[f64]) -> Result<(), E>,
    ) -> Result<Option<(usize, Raised)>, E> {
        let mut validated = Vec::with_capacity(channels.len());
        let mut first_invalid: Option<(usize, Raised)> = None;
        for (idx, &(current, drain, source)) in channels.iter().enumerate() {
            let cur = match self.validate_terminal(current) {
                Ok(v) => v,
                Err(err) => {
                    first_invalid = Some((idx, err));
                    break;
                }
            };
            let d = match self.validate_terminal(drain) {
                Ok(v) => v,
                Err(err) => {
                    first_invalid = Some((idx, err));
                    break;
                }
            };
            let s = match self.validate_terminal(source) {
                Ok(v) => v,
                Err(err) => {
                    first_invalid = Some((idx, err));
                    break;
                }
            };
            validated.push((cur, d, s));
        }
        if validated.is_empty() {
            return Ok(first_invalid);
        }
        let start = [self.stored.start];
        for (idx, (cur, drain, source)) in validated.iter().enumerate() {
            let cur_first = [cur.first];
            let drain_first = [drain.first];
            let source_first = [source.first];
            each(
                idx,
                &start,
                ChannelCurrent::Direct(&cur_first),
                &drain_first,
                &source_first,
            )?;
        }
        let plot = &self.opened.plot;
        let unread =
            |error: ReadError| refused(format!("a period's column doesn't read: {}", error.0));
        let (first_batch, first_skip) = plot.first_batch_from(self.row).map_err(unread)?;
        let batch_count = plot.batch_count();
        let mut drain_buf = Vec::new();
        let mut source_buf = Vec::new();
        let mut zero_buf = Vec::new();
        for batch in first_batch..batch_count {
            let skip = if batch == first_batch { first_skip } else { 0 };
            let times = plot.batch_column(self.time, batch, skip).map_err(unread)?;
            let time_slice: &[f64] = &times;
            if zero_buf.len() < time_slice.len() {
                zero_buf.resize(time_slice.len(), 0.0);
            }
            let zeros: &[f64] = &zero_buf[..time_slice.len()];
            for (idx, (cur, drain, source)) in validated.iter().enumerate() {
                let d_col_buf;
                let d_slice: &[f64] = match &drain.kind {
                    ValidatedKind::Sum(_) | ValidatedKind::Wired { .. } => {
                        return Err(refused(
                            "a channel's series is a sum of columns, which none is".to_string(),
                        )
                        .into());
                    }
                    ValidatedKind::Zero => zeros,
                    &ValidatedKind::Column(col) => {
                        d_col_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                        &d_col_buf
                    }
                    &ValidatedKind::Signed {
                        magnitude,
                        drain: dd,
                        source: ds,
                    } => {
                        let mag = plot.batch_column(magnitude, batch, skip).map_err(unread)?;
                        let dd_buf;
                        let dd_slice: &[f64] = match dd {
                            Side::Zero => zeros,
                            Side::Column(col) => {
                                dd_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                                &dd_buf
                            }
                        };
                        let ds_buf;
                        let ds_slice: &[f64] = match ds {
                            Side::Zero => zeros,
                            Side::Column(col) => {
                                ds_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                                &ds_buf
                            }
                        };
                        drain_buf.clear();
                        drain_buf.extend(
                            dd_slice
                                .iter()
                                .zip(ds_slice.iter())
                                .zip(mag.iter())
                                .map(|((d, s), i)| channel_current(*d, *s, *i)),
                        );
                        &drain_buf
                    }
                };
                let s_col_buf;
                let s_slice: &[f64] = match &source.kind {
                    ValidatedKind::Sum(_) | ValidatedKind::Wired { .. } => {
                        return Err(refused(
                            "a channel's series is a sum of columns, which none is".to_string(),
                        )
                        .into());
                    }
                    ValidatedKind::Zero => zeros,
                    &ValidatedKind::Column(col) => {
                        s_col_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                        &s_col_buf
                    }
                    &ValidatedKind::Signed {
                        magnitude,
                        drain: sd,
                        source: ss,
                    } => {
                        let mag = plot.batch_column(magnitude, batch, skip).map_err(unread)?;
                        let sd_buf;
                        let sd_slice: &[f64] = match sd {
                            Side::Zero => zeros,
                            Side::Column(col) => {
                                sd_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                                &sd_buf
                            }
                        };
                        let ss_buf;
                        let ss_slice: &[f64] = match ss {
                            Side::Zero => zeros,
                            Side::Column(col) => {
                                ss_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                                &ss_buf
                            }
                        };
                        source_buf.clear();
                        source_buf.extend(
                            sd_slice
                                .iter()
                                .zip(ss_slice.iter())
                                .zip(mag.iter())
                                .map(|((d, s), i)| channel_current(*d, *s, *i)),
                        );
                        &source_buf
                    }
                };
                let matches_side = |side: Side, term: &ValidatedKind| match (side, term) {
                    (Side::Zero, ValidatedKind::Zero) => true,
                    (Side::Column(a), ValidatedKind::Column(b)) => a == *b,
                    _ => false,
                };
                match &cur.kind {
                    ValidatedKind::Sum(_) | ValidatedKind::Wired { .. } => {
                        return Err(refused(
                            "a channel's series is a sum of columns, which none is".to_string(),
                        )
                        .into());
                    }
                    ValidatedKind::Zero => each(
                        idx,
                        time_slice,
                        ChannelCurrent::Direct(zeros),
                        d_slice,
                        s_slice,
                    )?,
                    &ValidatedKind::Column(col) => {
                        let c_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                        each(
                            idx,
                            time_slice,
                            ChannelCurrent::Direct(&c_buf),
                            d_slice,
                            s_slice,
                        )?;
                    }
                    &ValidatedKind::Signed {
                        magnitude,
                        drain: cd,
                        source: cs,
                    } if matches_side(cd, &drain.kind) && matches_side(cs, &source.kind) => {
                        let c_buf = plot.batch_column(magnitude, batch, skip).map_err(unread)?;
                        each(
                            idx,
                            time_slice,
                            ChannelCurrent::Signed {
                                magnitude: &c_buf,
                                drain: d_slice,
                                source: s_slice,
                            },
                            d_slice,
                            s_slice,
                        )?;
                    }
                    &ValidatedKind::Signed {
                        magnitude,
                        drain: cd,
                        source: cs,
                    } => {
                        let c_buf = plot.batch_column(magnitude, batch, skip).map_err(unread)?;
                        let cd_buf;
                        let cd_slice: &[f64] = match cd {
                            Side::Zero => zeros,
                            Side::Column(col) => {
                                cd_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                                &cd_buf
                            }
                        };
                        let cs_buf;
                        let cs_slice: &[f64] = match cs {
                            Side::Zero => zeros,
                            Side::Column(col) => {
                                cs_buf = plot.batch_column(col, batch, skip).map_err(unread)?;
                                &cs_buf
                            }
                        };
                        each(
                            idx,
                            time_slice,
                            ChannelCurrent::Signed {
                                magnitude: &c_buf,
                                drain: cd_slice,
                                source: cs_slice,
                            },
                            d_slice,
                            s_slice,
                        )?;
                    }
                }
            }
        }
        Ok(first_invalid)
    }

    /// Its times and the series of `terminals`, in turn: first its start
    /// and each terminal's first point, then a record batch's rows at a
    /// time, each a slice of equal length, borrowed from the map, but of a
    /// channel's current, which it computes of its columns into a batch's
    /// buffer of its own (`channel_current`). Each terminal is held to its
    /// first point before any is given (`columns`). What `each` refuses
    /// stops it.
    pub fn batches<E: From<Raised>>(
        &self,
        terminals: &[&StoredTerminal],
        mut each: impl FnMut(&[f64], &[&[f64]]) -> Result<(), E>,
    ) -> Result<(), E> {
        let columns = terminals
            .iter()
            .map(|terminal| self.columns(terminal))
            .collect::<Result<Vec<_>, Raised>>()?;
        let times = self.column(self.time)?;
        let firsts: Vec<[f64; 1]> = terminals.iter().map(|t| [t.first]).collect();
        let views: Vec<&[f64]> = firsts.iter().map(|first| &first[..]).collect();
        each(&[self.stored.start], &views)?;
        let time_slices = slices(&times);
        enum Split<'a> {
            Zero,
            One(Vec<&'a [f64]>),
            Sum(Vec<Vec<&'a [f64]>>),
            Whole(&'a [f64]),
            Signed {
                magnitude: Vec<&'a [f64]>,
                drain: Option<Vec<&'a [f64]>>,
                source: Option<Vec<&'a [f64]>>,
            },
        }
        let split: Vec<Split<'_>> = columns
            .iter()
            .map(|found| match found {
                Columns::Zero => Split::Zero,
                Columns::One(series) => Split::One(slices(series)),
                Columns::Sum(series) => Split::Sum(series.iter().map(slices).collect()),
                Columns::Whole(values) => Split::Whole(values),
                Columns::Signed {
                    magnitude,
                    drain,
                    source,
                } => Split::Signed {
                    magnitude: slices(magnitude),
                    drain: drain.as_ref().map(slices),
                    source: source.as_ref().map(slices),
                },
            })
            .collect();
        let mut computed: Vec<Vec<f64>> = vec![Vec::new(); terminals.len()];
        let mut zeros: Vec<f64> = Vec::new();
        let mut past = 0;
        for (batch, &at) in time_slices.iter().enumerate() {
            if zeros.len() < at.len() {
                zeros.resize(at.len(), 0.0);
            }
            for (k, part) in split.iter().enumerate() {
                match part {
                    Split::Zero | Split::Whole(_) => {}
                    Split::One(series) => {
                        if series.get(batch).map(|s| s.len()) != Some(at.len()) {
                            return Err(refused(
                                "a period's columns aren't of the plot's batches".to_string(),
                            )
                            .into());
                        }
                    }
                    Split::Sum(series) => {
                        let buffer = &mut computed[k];
                        buffer.clear();
                        buffer.resize(at.len(), 0.0);
                        for (nth, one) in series.iter().enumerate() {
                            let rows = one.get(batch).filter(|rows| rows.len() == at.len());
                            let Some(rows) = rows else {
                                return Err(refused(
                                    "a period's columns aren't of the plot's batches".to_string(),
                                )
                                .into());
                            };
                            if nth == 0 {
                                buffer.copy_from_slice(rows);
                            } else {
                                for (sum, value) in buffer.iter_mut().zip(*rows) {
                                    *sum += value;
                                }
                            }
                        }
                    }
                    Split::Signed {
                        magnitude,
                        drain,
                        source,
                    } => {
                        let same_len =
                            |s: &Vec<&[f64]>| s.get(batch).map(|v| v.len()) == Some(at.len());
                        if !same_len(magnitude)
                            || drain.as_ref().is_some_and(|d| !same_len(d))
                            || source.as_ref().is_some_and(|s| !same_len(s))
                        {
                            return Err(refused(
                                "a period's columns aren't of the plot's batches".to_string(),
                            )
                            .into());
                        }
                        let buffer = &mut computed[k];
                        buffer.clear();
                        let mag = magnitude[batch];
                        let d_slice = drain.as_ref().map_or(&zeros[..at.len()], |d| d[batch]);
                        let s_slice = source.as_ref().map_or(&zeros[..at.len()], |s| s[batch]);
                        buffer.extend(
                            (d_slice.iter().zip(s_slice).zip(mag))
                                .map(|((d, s), i)| channel_current(*d, *s, *i)),
                        );
                    }
                }
            }
            let views: Vec<&[f64]> = split
                .iter()
                .zip(&computed)
                .map(|(part, buffer)| match part {
                    Split::Zero => &zeros[..at.len()],
                    Split::One(series) => series[batch],
                    Split::Whole(values) => &values[past..past + at.len()],
                    Split::Sum(_) | Split::Signed { .. } => buffer.as_slice(),
                })
                .collect();
            each(at, &views)?;
            past += at.len();
        }
        Ok(())
    }

    /// Its times, in seconds, held whole: its start and each row's time.
    pub fn times(&self) -> Result<Vec<f64>, Raised> {
        let mut found = Vec::with_capacity(self.points());
        self.batches::<Raised>(&[], |times, _| {
            found.extend_from_slice(times);
            Ok(())
        })?;
        Ok(found)
    }

    /// The series of its `device`th device's `terminal`th terminal, held
    /// whole: its first point and its recipe's value at each row.
    pub fn series(&self, device: usize, terminal: usize) -> Result<Vec<f64>, Raised> {
        let found = self
            .stored
            .devices
            .get(device)
            .and_then(|d| d.terminals.get(terminal))
            .ok_or_else(|| {
                refused(format!(
                    "a period has no terminal {terminal} of device {device}"
                ))
            })?;
        let validated = self.validate_terminal(found)?;
        if matches!(validated.kind, ValidatedKind::Zero) {
            return Ok(vec![0.0; self.points()]);
        }
        if let ValidatedKind::Wired { own, weight, wire } = &validated.kind {
            let mut series = vec![validated.first];
            series.extend(self.wired(own, *weight, *wire)?);
            return Ok(series);
        }
        let plot = &self.opened.plot;
        let unread =
            |error: ReadError| refused(format!("a period's column doesn't read: {}", error.0));
        let (first_batch, first_skip) = plot.first_batch_from(self.row).map_err(unread)?;
        let batch_count = plot.batch_count();
        let mut values = Vec::with_capacity(self.points());
        values.push(validated.first);
        for batch in first_batch..batch_count {
            let skip = if batch == first_batch { first_skip } else { 0 };
            match &validated.kind {
                ValidatedKind::Zero | ValidatedKind::Wired { .. } => {
                    unreachable!("handled above")
                }
                ValidatedKind::Sum(columns) => {
                    let from = values.len();
                    for (nth, &col) in columns.iter().enumerate() {
                        let rows = plot.batch_column(col, batch, skip).map_err(unread)?;
                        if nth == 0 {
                            values.extend_from_slice(&rows);
                        } else {
                            for (sum, value) in values[from..].iter_mut().zip(rows.iter()) {
                                *sum += value;
                            }
                        }
                    }
                }
                &ValidatedKind::Column(col) => {
                    let mag = plot.batch_column(col, batch, skip).map_err(unread)?;
                    values.extend_from_slice(&mag);
                }
                &ValidatedKind::Signed {
                    magnitude,
                    drain,
                    source,
                } => {
                    let mag = plot.batch_column(magnitude, batch, skip).map_err(unread)?;
                    let d_buf = match drain {
                        Side::Column(col) => {
                            Some(plot.batch_column(col, batch, skip).map_err(unread)?)
                        }
                        Side::Zero => None,
                    };
                    let s_buf = match source {
                        Side::Column(col) => {
                            Some(plot.batch_column(col, batch, skip).map_err(unread)?)
                        }
                        Side::Zero => None,
                    };
                    values.extend((0..mag.len()).map(|i| {
                        let d = d_buf.as_ref().map_or(0.0, |v| v[i]);
                        let s = s_buf.as_ref().map_or(0.0, |v| v[i]);
                        channel_current(d, s, mag[i])
                    }));
                }
            }
        }
        Ok(values)
    }

    /// The period held whole, as the readings action would have written it
    /// of the plot (readings.proto's `Cycled`): its times, and each device's
    /// terminals' series, in their order.
    pub fn cycled(&self) -> Result<Cycled, Raised> {
        let mut devices = Vec::with_capacity(self.stored.devices.len());
        for (k, device) in self.stored.devices.iter().enumerate() {
            let mut terminals = Vec::with_capacity(device.terminals.len());
            for (t, terminal) in device.terminals.iter().enumerate() {
                terminals.push(CycledTerminal {
                    name: terminal.name.clone(),
                    values: self.series(k, t)?,
                    ..Default::default()
                });
            }
            devices.push(CycledDevice {
                name: device.name.clone(),
                terminals,
                ..Default::default()
            });
        }
        Ok(Cycled {
            times: self.times()?,
            devices,
            ..Default::default()
        })
    }
}

/// The field numbers of a `PoolReadings`' readings, its currents' and its
/// voltages', and its kind, and of a `HotCarriersReadings`' pool's part,
/// channels and kind.
const CURRENTS: u64 = 6;
const VOLTAGES: u64 = 7;
const KIND: u64 = 12;
const HOT_POOL: u64 = 1;
const HOT_CHANNELS: u64 = 2;
const HOT_KIND: u64 = 5;

/// The readings `bytes`, a check's file, a `HotCarriersReadings` where
/// `hot_carriers`, else a `PoolReadings`, with each period that names its
/// plot's rows (`Stored`) held whole in its place, read of `plots`, the
/// pools' results that they name (`Period::cycled`), its kind left out
/// (`PoolReadings.kind`, `HotCarriersReadings.kind`), and every other byte
/// as it is: the file as the readings action would have written it before
/// periods named their rows and before it stated its kind, which the Python
/// that reads a file's readings is given (the fixtures' recordings and their
/// tests, the framework's baselines), whose recordings predate both, and
/// which no report program reads. What reading a plot raised, or bytes of
/// no message.
pub fn resolved(bytes: &[u8], hot_carriers: bool, plots: &Plots) -> Result<Vec<u8>, Raised> {
    if hot_carriers {
        rewritten(bytes, |number, value, out| match number {
            HOT_POOL => {
                let pool = rewritten(value, |number, value, out| match number {
                    KIND => Ok(true),
                    _ => held_reading(number, value, out, plots, &[CURRENTS, VOLTAGES]),
                })?;
                field(HOT_POOL, &pool, out);
                Ok(true)
            }
            HOT_KIND => Ok(true),
            _ => held_reading(number, value, out, plots, &[HOT_CHANNELS]),
        })
    } else {
        rewritten(bytes, |number, value, out| match number {
            KIND => Ok(true),
            _ => held_reading(number, value, out, plots, &[CURRENTS, VOLTAGES]),
        })
    }
}

/// Of a length-delimited field `number` of `value`, where it is one of
/// `readings`' and a `Reading` of a period that names its plot's rows, the
/// reading with that period held whole, written to `out`; false, writing
/// nothing, of any other.
fn held_reading(
    number: u64,
    value: &[u8],
    out: &mut Vec<u8>,
    plots: &Plots,
    readings: &[u64],
) -> Result<bool, Raised> {
    use buffa::Message;
    use readings_rust_proto::ledare::pool_readings::Reading;
    use readings_rust_proto::ledare::pool_readings::reading::Measured;
    if !readings.contains(&number) {
        return Ok(false);
    }
    let mut reading: Reading = build_decode::options()
        .decode_from_slice(value)
        .map_err(|_| unparsed())?;
    let Some(Measured::Stored(stored)) = &reading.measured else {
        return Ok(false);
    };
    let cycled = plots.period(stored)?.cycled()?;
    reading.measured = Some(Measured::Cycled(Box::new(cycled)));
    field(number, &reading.encode_to_vec(), out);
    Ok(true)
}

/// The DecodeError of bytes that aren't readings.
fn unparsed() -> Raised {
    Raised::new(Class::DecodeError, "the readings don't parse")
}

/// A length-delimited field `number` of `value`, written to `out`.
fn field(number: u64, value: &[u8], out: &mut Vec<u8>) {
    varint(number << 3 | 2, out);
    varint(value.len() as u64, out);
    out.extend_from_slice(value);
}

/// `value` as protobuf's wire format writes a varint, written to `out`.
fn varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// The varint of `bytes` at `at`, and where it ends; none past their end.
fn read_varint(bytes: &[u8], mut at: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(at)?;
        at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some((value, at));
        }
    }
    None
}

/// The message `bytes`, each top-level field in its order: of a
/// length-delimited one, what `each` writes of its number and its value to
/// the output, where it says that it wrote it, else the field as it is.
fn rewritten(
    bytes: &[u8],
    mut each: impl FnMut(u64, &[u8], &mut Vec<u8>) -> Result<bool, Raised>,
) -> Result<Vec<u8>, Raised> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let (key, next) = read_varint(bytes, at).ok_or_else(unparsed)?;
        at = next;
        let end = match key & 7 {
            0 => read_varint(bytes, at).ok_or_else(unparsed)?.1,
            1 => at + 8,
            5 => at + 4,
            2 => {
                let (length, next) = read_varint(bytes, at).ok_or_else(unparsed)?;
                let length = usize::try_from(length).map_err(|_| unparsed())?;
                at = next;
                let end = at.checked_add(length).ok_or_else(unparsed)?;
                if end > bytes.len() {
                    return Err(unparsed());
                }
                if each(key >> 3, &bytes[at..end], &mut out)? {
                    at = end;
                    continue;
                }
                end
            }
            _ => return Err(unparsed()),
        };
        if end > bytes.len() {
            return Err(unparsed());
        }
        out.extend_from_slice(&bytes[start..end]);
        at = end;
    }
    Ok(out)
}

#[cfg(test)]
#[path = "plots_tests.rs"]
pub(crate) mod tests;
