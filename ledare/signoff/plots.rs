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
//! hold to its read-back of the stress; and a series that it holds whole is
//! the series that the readings action would have written (`Period::cycled`,
//! which the readings' resolver writes in a `Stored`'s place).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Stored, StoredTerminal,
};
use waveforms_read::{Series, Waveforms};

use crate::{Class, Raised, channel_current};

/// Which pool's results directories a `Stored` names: the electromigration
/// check's pool's, of a check's currents and voltages, or the hot carrier
/// check's own pool of channels', of its channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pool {
    Pool,
    Channels,
}

/// The results directories that a check's report is given, of each pool
/// whose plots its readings can name, each pool's a list in the order that
/// the pool's readings action was given them, by which a `Stored` names one
/// by its position: of the electromigration check's pool, its directories of
/// the sessions with the PDK's models (`--simulation-results`) and then
/// those of the sessions with the models that deal mismatch
/// (`--simulation-mismatch-results`); of the hot carrier check's pool of
/// channels, its own (`--channel-results`); and the plots that it has
/// opened, each kept open, its metadata and its map, none of its values
/// read but where they are asked for.
pub struct Plots {
    pool: Vec<PathBuf>,
    channels: Vec<PathBuf>,
    opened: RefCell<Vec<(PathBuf, Rc<Waveforms>)>>,
}

impl Plots {
    /// No results directory: a period that names a plot is refused.
    pub fn none() -> Plots {
        Plots {
            pool: Vec::new(),
            channels: Vec::new(),
            opened: RefCell::new(Vec::new()),
        }
    }

    /// The results directories `pool` and `mismatch` of the pool, of the
    /// sessions with the PDK's models and those with the models that deal
    /// mismatch, and `channels`, of the hot carrier check's pool of
    /// channels, each in the order that the readings action was given them;
    /// each plot that it opens kept open.
    ///
    /// # Safety
    ///
    /// No file under the directories may be modified or truncated while
    /// what this returns, or anything read of it, lives, as each plot is
    /// read through a map of its file (`Waveforms::open`): a build action's
    /// inputs, which no build changes while the action runs, meet it.
    pub unsafe fn new(pool: Vec<PathBuf>, mismatch: Vec<PathBuf>, channels: Vec<PathBuf>) -> Plots {
        Plots {
            pool: pool.into_iter().chain(mismatch).collect(),
            channels,
            opened: RefCell::new(Vec::new()),
        }
    }

    /// The directory of `pool`'s results at the position `results` in its
    /// list.
    fn directory(&self, pool: Pool, stored: &Stored) -> Result<&Path, Raised> {
        let (directories, which) = match pool {
            Pool::Pool => (&self.pool, "the pool's results"),
            Pool::Channels => (&self.channels, "the pool of channels' results"),
        };
        usize::try_from(stored.results)
            .ok()
            .and_then(|at| directories.get(at))
            .map(PathBuf::as_path)
            .ok_or_else(|| {
                refused(format!(
                    "a period names {which}' directory {}, of the {} that the check is given",
                    stored.results,
                    directories.len()
                ))
            })
    }

    /// The plot that `stored`, a period of `pool`'s, names: opened, or as
    /// it was opened before, where it is kept; refused, as a fault of the
    /// build's, where the check isn't given its directory or the file isn't
    /// a plot that the reader reads.
    pub fn plot(&self, pool: Pool, stored: &Stored) -> Result<Rc<Waveforms>, Raised> {
        for name in [&stored.session, &stored.plot] {
            if !component(name) {
                return Err(refused(format!(
                    "a period names {}, which isn't one entry of a directory",
                    ledare_literals::quoted(name)
                )));
            }
        }
        let path = self
            .directory(pool, stored)?
            .join(&stored.session)
            .join(&stored.plot);
        let mut opened = self.opened.borrow_mut();
        if let Some((_, plot)) = opened.iter().find(|(found, _)| *found == path) {
            return Ok(plot.clone());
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
        let plot = Rc::new(plot);
        opened.push((path, plot.clone()));
        Ok(plot)
    }

    /// The period that `stored`, a period of `pool`'s, names, its plot
    /// opened (`plot`): refused, as a fault of the build's, where the plot
    /// has fewer columns than its recipes name or fewer points than its row.
    pub fn period<'s>(&self, pool: Pool, stored: &'s Stored) -> Result<Period<'s>, Raised> {
        let plot = self.plot(pool, stored)?;
        let named = std::iter::once(stored.time).chain(stored.devices.iter().flat_map(|device| {
            device.terminals.iter().flat_map(|terminal| {
                let signed = terminal.signed.as_option();
                [
                    Some(terminal.column),
                    signed.map(|s| s.drain),
                    signed.map(|s| s.source),
                ]
                .into_iter()
                .flatten()
            })
        }));
        if let Some(most) = named.max()
            && usize::try_from(most).map_or(true, |most| most >= plot.columns().len())
        {
            return Err(refused(format!(
                "the plot {} of the session {} has {} columns, where a period's recipe names \
                 column {most}",
                stored.plot,
                stored.session,
                plot.columns().len()
            )));
        }
        let row = usize::try_from(stored.row).unwrap_or(usize::MAX);
        if row > plot.points() {
            return Err(refused(format!(
                "a period of the plot {} of the session {} begins at row {}, of its {} points",
                stored.plot,
                stored.session,
                stored.row,
                plot.points()
            )));
        }
        Ok(Period { plot, stored, row })
    }
}

/// A ValueError of `words`: of a period whose plot the check can't read,
/// which fails its action, as a fault of the build's.
fn refused(words: String) -> Raised {
    Raised::new(Class::ValueError, words)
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

/// A period that names its plot's rows, its plot opened: its points, its
/// start's and each of the plot's rows' from `row` to its end, read of the
/// map where they are needed.
pub struct Period<'s> {
    plot: Rc<Waveforms>,
    stored: &'s Stored,
    row: usize,
}

/// A terminal's columns, borrowed from the map from the period's row: its
/// column, or a channel's current's three, which its values are computed
/// of.
enum Columns {
    One(Series),
    Signed {
        magnitude: Series,
        drain: Series,
        source: Series,
    },
}

impl Period<'_> {
    /// Its points: its start's, and each row's from its row on.
    pub fn points(&self) -> usize {
        1 + self.plot.points() - self.row
    }

    /// The `Stored` that names it.
    pub fn stored(&self) -> &Stored {
        self.stored
    }

    /// Its plot's column `column` from its row, borrowed from the map.
    fn column(&self, column: u32) -> Result<Series, Raised> {
        let index = usize::try_from(column).unwrap_or(usize::MAX);
        self.plot
            .column_from(index, self.row)
            .map_err(|error| refused(format!("a period's column doesn't read: {}", error.0)))
    }

    /// `terminal`'s columns from its row.
    fn columns(&self, terminal: &StoredTerminal) -> Result<Columns, Raised> {
        let magnitude = self.column(terminal.column)?;
        Ok(match terminal.signed.as_option() {
            None => Columns::One(magnitude),
            Some(signed) => Columns::Signed {
                magnitude,
                drain: self.column(signed.drain)?,
                source: self.column(signed.source)?,
            },
        })
    }

    /// Its times and the series of `terminals`, in turn: first its start
    /// and each terminal's first point, then a record batch's rows at a
    /// time, each a slice of equal length, borrowed from the map, but of a
    /// channel's current, which it computes of its columns into a batch's
    /// buffer of its own (`channel_current`). What `each` refuses stops it.
    pub fn batches<E: From<Raised>>(
        &self,
        terminals: &[&StoredTerminal],
        mut each: impl FnMut(&[f64], &[&[f64]]) -> Result<(), E>,
    ) -> Result<(), E> {
        let firsts: Vec<[f64; 1]> = terminals.iter().map(|t| [t.first]).collect();
        let views: Vec<&[f64]> = firsts.iter().map(|first| &first[..]).collect();
        each(&[self.stored.start], &views)?;
        let times = self.column(self.stored.time)?;
        let columns = terminals
            .iter()
            .map(|terminal| self.columns(terminal))
            .collect::<Result<Vec<_>, Raised>>()?;
        let time_slices = slices(&times);
        let split: Vec<Vec<Vec<&[f64]>>> = columns
            .iter()
            .map(|found| match found {
                Columns::One(series) => vec![slices(series)],
                Columns::Signed {
                    magnitude,
                    drain,
                    source,
                } => vec![slices(magnitude), slices(drain), slices(source)],
            })
            .collect();
        let mut computed: Vec<Vec<f64>> = vec![Vec::new(); terminals.len()];
        for (batch, &at) in time_slices.iter().enumerate() {
            for (k, parts) in split.iter().enumerate() {
                if parts
                    .iter()
                    .any(|part| part.get(batch).map(|s| s.len()) != Some(at.len()))
                {
                    return Err(refused(
                        "a period's columns aren't of the plot's batches".to_string(),
                    )
                    .into());
                }
                if let [magnitude, drain, source] = &parts[..] {
                    let buffer = &mut computed[k];
                    buffer.clear();
                    buffer.extend(
                        (drain[batch].iter().zip(source[batch]).zip(magnitude[batch]))
                            .map(|((d, s), i)| channel_current(*d, *s, *i)),
                    );
                }
            }
            let views: Vec<&[f64]> = split
                .iter()
                .zip(&computed)
                .map(|(parts, buffer)| {
                    if parts.len() == 1 {
                        parts[0][batch]
                    } else {
                        buffer.as_slice()
                    }
                })
                .collect();
            each(at, &views)?;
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
        let mut values = Vec::with_capacity(self.points());
        self.batches::<Raised>(&[found], |_, series| {
            values.extend_from_slice(series[0]);
            Ok(())
        })?;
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
/// voltages', and of a `HotCarriersReadings`' pool's part and channels.
const CURRENTS: u64 = 6;
const VOLTAGES: u64 = 7;
const HOT_POOL: u64 = 1;
const HOT_CHANNELS: u64 = 2;

/// The readings `bytes`, a check's file, a `HotCarriersReadings` where
/// `hot_carriers`, else a `PoolReadings`, with each period that names its
/// plot's rows (`Stored`) held whole in its place, read of `plots`, the
/// pools' results that they name (`Period::cycled`), and every other byte as
/// it is: the file as the readings action would have written it before
/// periods named their rows, which the Python that reads a file's readings
/// is given (the fixtures' recordings and their tests, the framework's
/// baselines). What reading a plot raised, or bytes of no message.
pub fn resolved(bytes: &[u8], hot_carriers: bool, plots: &Plots) -> Result<Vec<u8>, Raised> {
    if hot_carriers {
        rewritten(bytes, |number, value, out| match number {
            HOT_POOL => {
                let pool = rewritten(value, |number, value, out| {
                    held_reading(number, value, out, plots, Pool::Pool, &[CURRENTS, VOLTAGES])
                })?;
                field(HOT_POOL, &pool, out);
                Ok(true)
            }
            _ => held_reading(number, value, out, plots, Pool::Channels, &[HOT_CHANNELS]),
        })
    } else {
        rewritten(bytes, |number, value, out| {
            held_reading(number, value, out, plots, Pool::Pool, &[CURRENTS, VOLTAGES])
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
    pool: Pool,
    readings: &[u64],
) -> Result<bool, Raised> {
    use buffa::Message;
    use readings_rust_proto::ledare::pool_readings::Reading;
    use readings_rust_proto::ledare::pool_readings::reading::Measured;
    if !readings.contains(&number) {
        return Ok(false);
    }
    let mut reading = Reading::decode_from_slice(value).map_err(|_| unparsed())?;
    let Some(Measured::Stored(stored)) = &reading.measured else {
        return Ok(false);
    };
    let cycled = plots.period(pool, stored)?.cycled()?;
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
