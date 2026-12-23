// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check's measuring (hot_carriers.py's docstring says what
//! it holds and why), in Rust (proposals/done/layout_in_rust.md, step 16f): the
//! crate `signoff_hot_carriers`, which the check's extension,
//! `ledare.signoff.hot_carriers._hot_carriers`, binds for hot_carriers.py,
//! and which gives every report the bytes that hot_carriers.py gave. It
//! reads the readings' currents and voltages as the other checks of the
//! pool read them (`signoff_readings`), the channels of the check's own
//! pool as channel_readings.py read them (`channels`), the block's devices
//! as the voltage check's crate walks them (`signoff_devices`), and NumPy's
//! elementwise operations, broadcasting and indexing errors among them
//! (`signoff_devices::series`), a difference x86's NaN of two infinities
//! on every CPU (`signoff_numpy::subtract`); what it refused it refuses in the same
//! order, by its class and its words (`Fault`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

use circuit_rust_proto::ledare::{Mosfet, Package, Polarity, device};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use hot_carriers_report_rust_proto::ledare::{
    HotCarrierDevice, HotCarrierFinding, HotCarrierPoint, HotCarriersReport,
};
use pdk_rust_proto::ledare::voltage_figure::Figure as VoltageFigureKind;
use pdk_rust_proto::ledare::voltages::Answer as VoltagesAnswer;
use pdk_rust_proto::ledare::{Pdk, VoltageFigure};
use readings_rust_proto::ledare::pool_readings::StoredTerminal;
use signoff_devices::{Placed, STATIC_RELTOL, TRANSIENT_RELTOL, VNTOL};
use signoff_readings::pool_measuring::{self, modules, netlist};
use signoff_readings::{
    At, ChannelCurrent, Class, Currents, Dict, Failure, Plots, PoolPart, PoolReadings, Raised,
    Readings, Stored, Voltages, described,
};
use signoff_rust_proto::ledare::hot_carrier_figure::Figure;
use signoff_rust_proto::ledare::hot_carriers::Answer;
use signoff_rust_proto::ledare::{HazardAnswers, HotCarrierFigure, HotCarrierFigures, HotCarriers};

pub mod channels;
pub mod nd;

pub use nd::Nd;

pub use channels::{Channels, Values};

/// The hazard, its field of `HazardAnswers`, which names the check in
/// `known_violations` and `unchecked` too.
pub const HAZARD: &str = "hot_carriers";

/// The findings, as an item names each after its device, "M3: V_DS".
pub const DRAIN: &str = signoff_checks::item_keys::HOT_CARRIER_DRAIN;
pub const BIDIRECTIONAL: &str = signoff_checks::item_keys::HOT_CARRIER_BIDIRECTIONAL;
pub const AGING_CRITICAL: &str = signoff_checks::item_keys::HOT_CARRIER_AGING_CRITICAL;

/// The figures, by their fields of `HotCarrierFigures`, as an estimate's
/// fill names them.
pub const FRACTION: &str = "drain";
pub const CURRENT: &str = "current";

/// Why the check stopped: an error that its report records (its own, a
/// `HotCarriersError`, and pool_measuring.py's `ERRORS`), what the Python
/// raised, or what reading a pool failed with in process (`Pool`).
#[derive(Debug)]
pub enum Fault<E = Infallible> {
    Reported(String),
    Raised(Raised),
    Pool(E),
}

impl<E> From<Raised> for Fault<E> {
    fn from(raised: Raised) -> Self {
        Fault::Raised(raised)
    }
}

impl<E> From<Failure> for Fault<E> {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Reported(words) => Fault::Reported(words),
            Failure::Raised(raised) => Fault::Raised(raised),
        }
    }
}

impl Fault {
    /// The fault of a function that reads no pool, of a caller's that may.
    pub fn lift<E>(self) -> Fault<E> {
        match self {
            Fault::Reported(words) => Fault::Reported(words),
            Fault::Raised(raised) => Fault::Raised(raised),
            Fault::Pool(never) => match never {},
        }
    }
}

type Found<T> = Result<T, Fault>;

/// What the check reads at its conditions (hot_carriers.py's `Readings`):
/// of the electromigration check's pool, each DC state's currents into each
/// terminal (`currents`), its terminals' voltages (`voltages`), and each
/// activity's channels over its period (`channels`).
pub struct HotReadings<'a, E> {
    pub currents: Vec<(&'a At, &'a Voltages)>,
    pub voltages: &'a Dict<At, Voltages>,
    pub channels: &'a Dict<At, Channels>,
    /// What fetches a channel's series that the channels don't hold, of
    /// its index among the caller's arrays (`Values::At`), of its shape.
    pub fetch: &'a dyn Fn(usize) -> Result<Nd<f64>, Fault<E>>,
    /// The electromigration pool's results, of which the check reads a
    /// period that names its plot's rows (`Values::Stored`).
    pub plots: &'a Plots,
}

/// A MOSFET's channel's squares, its width, every finger's and multiple's,
/// over its length, as Python divided the ints, rounded once: a
/// ZeroDivisionError of a length of 0 (hot_carriers.py's `squares`).
pub fn squares(mosfet: &Mosfet) -> Result<f64, Raised> {
    let width = i128::from(mosfet.finger_width_nm)
        * i128::from(mosfet.fingers.max(1))
        * i128::from(mosfet.multiplier.max(1));
    if mosfet.length_nm == 0 {
        return Err(Raised::new(Class::ZeroDivisionError, "division by zero"));
    }
    Ok(python_int::true_division_by(
        width,
        i128::from(mosfet.length_nm),
    ))
}

/// "nmos" or "pmos" (hot_carriers.py's `kind`).
pub fn kind(mosfet: &Mosfet) -> &'static str {
    if mosfet.polarity.to_i32() == Polarity::NMOS as i32 {
        "nmos"
    } else {
        "pmos"
    }
}

/// The least channel length of `mosfet`'s class and polarity, the
/// descriptor's: a `HotCarriersError` where it gives none
/// (hot_carriers.py's `least_nm`).
pub fn least_nm(pdk: &Pdk, mosfet: &Mosfet) -> Found<i64> {
    for found in &pdk.device_classes {
        if found.name == mosfet.device_class {
            let cell = if kind(mosfet) == "nmos" {
                found.nmos.as_option()
            } else {
                found.pmos.as_option()
            };
            let least = cell.map_or(0, |c| c.min_length_nm);
            if least > 0 {
                return Ok(least);
            }
            break;
        }
    }
    Err(Fault::Reported(format!(
        "the descriptor gives no least length of class {}'s {}",
        mosfet.device_class,
        kind(mosfet)
    )))
}

/// The most |V_DS| of `mosfet`'s class and polarity, the descriptor's
/// voltage figure, or why it gives none (hot_carriers.py's `drain_figure`).
pub enum Drain<'a> {
    Figure(&'a VoltageFigure),
    Unchecked(&'a pdk_rust_proto::ledare::Unchecked),
}

pub fn drain_figure<'a>(pdk: &'a Pdk, mosfet: &Mosfet) -> Found<Drain<'a>> {
    let answer = pdk.signoff.as_option().and_then(|s| s.voltages.as_option());
    if let Some(VoltagesAnswer::Unchecked(unchecked)) = answer.and_then(|a| a.answer.as_ref()) {
        return Ok(Drain::Unchecked(unchecked));
    }
    let mosfets = match answer.and_then(|a| a.answer.as_ref()) {
        Some(VoltagesAnswer::Limits(limits)) => &limits.mosfets[..],
        _ => &[],
    };
    for found in mosfets {
        let polar = if kind(mosfet) == "nmos" {
            found.nmos.as_option()
        } else {
            found.pmos.as_option()
        };
        if found.device_class == mosfet.device_class
            && let Some(polar) = polar
        {
            let figure = polar.drain_source.as_option();
            match figure.and_then(|f| f.figure.as_ref()) {
                Some(VoltageFigureKind::Unchecked(unchecked)) => {
                    return Ok(Drain::Unchecked(unchecked));
                }
                Some(VoltageFigureKind::AtMost(_)) => {
                    return Ok(Drain::Figure(figure.expect("a figure")));
                }
                _ => {}
            }
            break;
        }
    }
    Err(Fault::Reported(format!(
        "the descriptor gives no most V_DS of class {}'s {}, nor why (signoff.voltages)",
        mosfet.device_class,
        kind(mosfet)
    )))
}

/// The current through a channel at a DC state, from the currents into
/// its drain and its source, as NumPy computed `where(drain * source < 0,
/// sign(drain) * minimum(abs(drain), abs(source)), 0.0)`: NumPy's error of
/// operands that don't broadcast (hot_carriers.py's `through`).
pub fn through(drain: &Nd<f64>, source: &Nd<f64>) -> Result<Nd<f64>, Raised> {
    let opposed = nd::zip(drain, source, |d, s| d * s < 0.0)?;
    let magnitudes = nd::zip(drain, source, |d, s| minimum(d.abs(), s.abs()))?;
    let signed = nd::zip(&drain.map(sign), &magnitudes, |a, b| a * b)?;
    nd::zip(&opposed, &signed, |o, v| if o { v } else { 0.0 })
}

/// `np.sign`: NaN of a NaN, -1, 0 or 1 otherwise, 0 of either zero.
fn sign(x: f64) -> f64 {
    if x.is_nan() {
        x
    } else if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// `np.minimum` of two: the first NaN where either is one, else the lesser,
/// the first of two equal, as NumPy's propagates and keeps them.
fn minimum(a: f64, b: f64) -> f64 {
    if !a.is_nan() && (b.is_nan() || b < a) {
        b
    } else {
        a
    }
}

/// A device at a DC state or over a period (hot_carriers.py's `_Period`).
#[derive(Clone, Debug, PartialEq)]
pub struct Period<'a> {
    pub at: &'a At,
    pub times: Nd<f64>,
    pub current: Nd<f64>,
    pub drain_v: Nd<f64>,
    pub source_v: Nd<f64>,
    pub reltol: f64,
}

/// A device over a period that names its plot's rows (readings.proto's
/// `Stored`): its state and condition, the period, and the places in it,
/// each a device's index and a terminal's, of the device's channel's
/// current and its drain's and its source's voltages, which `frontier_of`
/// reads of the plot a batch at a time, within the transient's tolerance.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredLine<'a> {
    pub at: &'a At,
    pub stored: &'a Stored,
    pub current: (usize, usize),
    pub drain: (usize, usize),
    pub source: (usize, usize),
}

/// A device at a DC state or over a period as the check reads it: its
/// series held (`Period`), or named in its period's plot (`StoredLine`),
/// none of them held.
#[derive(Clone, Debug, PartialEq)]
pub enum Read<'a> {
    Held(Period<'a>),
    Stored(StoredLine<'a>),
}

fn missing<E>(found: Option<E>, key: &str) -> Result<E, Raised> {
    found.ok_or_else(|| Raised::key(key))
}

/// The device `flat` at each DC state of `states` and over each activity's
/// period, at each condition, as `readings` give it: a `HotCarriersError`
/// where they give none of it (hot_carriers.py's `_periods`).
pub fn periods<'a, E>(
    flat: &str,
    item: &str,
    readings: &HotReadings<'a, E>,
    states: &[String],
) -> Result<Vec<Read<'a>>, Fault<E>> {
    let mut found = Vec::new();
    for &(at, measured) in &readings.currents {
        if !states.contains(&at.state) {
            continue;
        }
        let Some(held) = readings.voltages.get(at) else {
            return Err(Fault::Reported(format!(
                "{} gives the currents of {item} but not its voltages",
                at.describe()
            )));
        };
        let (Some(currents), Some(volts)) = (measured.get(flat), held.get(flat)) else {
            return Err(Fault::Reported(format!(
                "{} gives no terminals of {item}",
                at.describe()
            )));
        };
        let d = missing(currents.get("d"), "d")?;
        let s = missing(currents.get("s"), "s")?;
        let current = through(&Nd::line(vec![d]), &Nd::line(vec![s]))?;
        let drain_v = missing(volts.get("d"), "d")?;
        let source_v = missing(volts.get("s"), "s")?;
        found.push(Read::Held(Period {
            at,
            times: Nd::line(vec![0.0]),
            current,
            drain_v: Nd::line(vec![drain_v]),
            source_v: Nd::line(vec![source_v]),
            reltol: STATIC_RELTOL,
        }));
    }
    for (at, channels) in readings.channels.iter() {
        let key = flat.to_string();
        let (Some(current), Some(volts)) = (channels.amperes.get(&key), channels.volts.get(&key))
        else {
            return Err(Fault::Reported(format!(
                "{} gives no channel of {item}",
                at.describe()
            )));
        };
        // A period that names its plot's rows is read of it where the
        // frontier reads it: its terminals' names now, as of a period held.
        if let Values::Stored(stored, None) = &channels.times {
            let drain = missing(volts.get(&"d".to_string()), "d")?;
            let source = missing(volts.get(&"s".to_string()), "s")?;
            let place = |values: &Values| -> Result<(usize, usize), Fault<E>> {
                match values {
                    Values::Stored(of, Some(place)) if std::rc::Rc::ptr_eq(of, stored) => {
                        Ok(*place)
                    }
                    _ => Err(Fault::Raised(Raised::new(
                        Class::ValueError,
                        format!(
                            "{} gives {item}'s channel apart from its period",
                            at.describe()
                        ),
                    ))),
                }
            };
            found.push(Read::Stored(StoredLine {
                at,
                stored,
                current: place(current)?,
                drain: place(drain)?,
                source: place(source)?,
            }));
            continue;
        }
        // Each series of the device's, held or fetched now, the times'
        // first, as the Python read the times' first, then the terminals'
        // names, then their values.
        let value = |values: &Values| -> Result<Nd<f64>, Fault<E>> {
            match values {
                Values::Owned(series) => Ok(series.clone()),
                Values::At(k) => (readings.fetch)(*k),
                Values::Stored(..) => Err(Fault::Raised(Raised::new(
                    Class::ValueError,
                    format!(
                        "{} gives {item}'s channel apart from its period",
                        at.describe()
                    ),
                ))),
            }
        };
        // `channels.times - channels.times[0]`.
        let all = value(&channels.times)?;
        let times = nd::zip(&all, &all.row(0)?, signoff_numpy::subtract)?;
        let drain = missing(volts.get(&"d".to_string()), "d")?;
        let source = missing(volts.get(&"s".to_string()), "s")?;
        found.push(Read::Held(Period {
            at,
            times,
            current: value(current)?,
            drain_v: value(drain)?,
            source_v: value(source)?,
            reltol: TRANSIENT_RELTOL,
        }));
    }
    Ok(found)
}

/// A point of a frontier: its current, its |V_DS|, how far beyond its
/// tolerance, its period's state and condition, and its time.
type Point<'a> = (f64, f64, f64, &'a At, f64);

/// The length of `period`'s series where each is of one dimension and of
/// that length, by its shape and by its values, the shape of Ledare's
/// channels, which NumPy's steps broadcast none of and whose rows none
/// refuses; None of any other, and of values other than their shape
/// holds, which only a Rust caller builds.
fn one_dimensional(period: &Period<'_>) -> Option<usize> {
    let n = *period.current.shape.first()?;
    [
        &period.current,
        &period.drain_v,
        &period.source_v,
        &period.times,
    ]
    .iter()
    .all(|series| series.shape == [n] && series.values.len() == n)
    .then_some(n)
}

/// Incremental Pareto frontier accumulator preserving the exact output and
/// chronological tie-breaking of sorting all qualifying points descending by
/// current and retaining strict increases of `beyond_v`.
///
/// Invariants:
/// - `kept` holds the compacted frontier of all points pushed before `pending`,
///   sorted by `current` descending (preserving chronological order on ties),
///   with strictly increasing `past`.
/// - Every point in `kept` is chronologically earlier than every point in
///   `pending`.
/// - `pending` holds uncompacted candidate points in chronological order.
#[derive(Default)]
struct Frontier<'a> {
    kept: Vec<Point<'a>>,
    pending: Vec<Point<'a>>,
    has_nan: bool,
    #[cfg(test)]
    compactions: usize,
}

impl<'a> Frontier<'a> {
    const COMPACT_AT: usize = 512;

    #[inline]
    fn push(&mut self, point: Point<'a>) {
        if point.0.is_nan() {
            self.has_nan = true;
            return;
        }
        // A NaN `past` can never satisfy `past > most`.
        if point.2.is_nan() {
            return;
        }
        if !self.kept.is_empty() {
            let first = &self.kept[0];
            if point.0 <= first.0 && point.2 <= first.2 {
                return;
            }
            let idx = self.kept.partition_point(|p| p.0 >= point.0);
            if idx > 0 && point.2 <= self.kept[idx - 1].2 {
                return;
            }
        }
        self.pending.push(point);
        // Adaptive threshold keeps amortized compaction O(N log N) even on
        // large non-dominated frontiers.
        if self.pending.len() >= Self::COMPACT_AT.max(self.kept.len()) {
            self.compact();
        }
    }

    fn compact(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        #[cfg(test)]
        {
            self.compactions += 1;
        }
        self.kept.append(&mut self.pending);
        self.kept
            .sort_by(|a, b| (-a.0).partial_cmp(&-b.0).expect("no NaN"));
        let mut most = f64::NEG_INFINITY;
        self.kept.retain(|p| {
            if p.2 > most {
                most = p.2;
                true
            } else {
                false
            }
        });
    }

    fn finish(mut self) -> Result<Vec<HotCarrierPoint>, Raised> {
        // Python's sort by each point's negated current, stable: of one
        // dimension, each current is above 0, as its mask was; of arrays of
        // more, a current may be a NaN, which Python's sort placed by its own
        // algorithm, and which the check refuses (a departure, of shapes that
        // no caller gives).
        if self.has_nan {
            return Err(Raised::new(
                Class::ValueError,
                "a frontier of a current that is NaN, of a channel's arrays of more than one \
                 dimension, which the check doesn't order as Python's sort did",
            ));
        }
        self.compact();
        Ok(self
            .kept
            .into_iter()
            .map(|(amperes, volts, past, at, time_s)| HotCarrierPoint {
                current_ua: amperes * 1e6,
                volts,
                beyond_v: past,
                state: at.state.clone(),
                condition: at.condition.clone(),
                time_s,
                ..Default::default()
            })
            .collect())
    }
}

/// Destination for qualifying points: either a [`Frontier`] (in production)
/// or a `Vec<Point>` (in unit tests comparing raw points bit-for-bit).
trait PointSink<'a> {
    fn push_point(&mut self, point: Point<'a>);
}

impl<'a> PointSink<'a> for Vec<Point<'a>> {
    #[inline]
    fn push_point(&mut self, point: Point<'a>) {
        self.push(point);
    }
}

impl<'a> PointSink<'a> for Frontier<'a> {
    #[inline]
    fn push_point(&mut self, point: Point<'a>) {
        self.push(point);
    }
}

/// [`array_points`] of a period of one dimension, `n` samples long, in one
/// pass: each sample's current, |V_DS|, tolerance and time as each of
/// NumPy's steps computed it, in their order, its own value rather than an
/// element of an array of each step, so that a file of millions of samples
/// holds no array of each.
fn line_points<'a>(period: &Period<'a>, sign: f64, n: usize, sink: &mut impl PointSink<'a>) {
    let series = |nd: &Nd<f64>, k: usize| nd.values[k];
    for k in 0..n {
        let sample = Sample {
            time: series(&period.times, k),
            current: series(&period.current, k),
            drain: series(&period.drain_v, k),
            source: series(&period.source_v, k),
        };
        if let Some(found) = point(period.at, period.reltol, sign, sample) {
            sink.push_point(found);
        }
    }
}

/// [`line_points`] computing both `forward` (`sign = 1.0`) and `reverse`
/// (`sign = -1.0`) frontiers in a single pass over `period`.
fn line_points_both<'a>(
    period: &Period<'a>,
    n: usize,
    forward: &mut Frontier<'a>,
    reverse: &mut Frontier<'a>,
) {
    let times = &period.times.values;
    let currents = &period.current.values;
    let drains = &period.drain_v.values;
    let sources = &period.source_v.values;
    for k in 0..n {
        let current = currents[k];
        let (sign, target) = if current > 0.0 {
            (1.0, &mut *forward)
        } else if current < 0.0 {
            (-1.0, &mut *reverse)
        } else {
            continue;
        };
        let drain = drains[k];
        let source = sources[k];
        let amperes = sign * current;
        let vds = sign * signoff_numpy::subtract(drain, source);
        let within = period.reltol * ((0.0 + drain.abs()) + source.abs()) + 2.0 * VNTOL;
        if vds > within {
            let past = signoff_numpy::subtract(vds, within);
            target.push((amperes, vds, past, period.at, times[k]));
        }
    }
}

/// A device's sample of a period: its time, from the period's start, its
/// channel's current and its drain's and its source's voltages.
struct Sample {
    time: f64,
    current: f64,
    drain: f64,
    source: f64,
}

/// The point of `sample`, of a period at `at` within `reltol`, where it
/// conducts the way of `sign` beyond its tolerance: its current, |V_DS|,
/// how far beyond, its period's state and condition, and its time, each
/// step as NumPy computed it, in their order; none where it doesn't.
#[inline]
fn point(at: &At, reltol: f64, sign: f64, sample: Sample) -> Option<Point<'_>> {
    let Sample {
        time,
        current,
        drain,
        source,
    } = sample;
    let current = sign * current;
    let vds = sign * signoff_numpy::subtract(drain, source);
    let within = reltol * ((0.0 + drain.abs()) + source.abs()) + 2.0 * VNTOL;
    (current > 0.0 && vds > within).then(|| {
        let past = signoff_numpy::subtract(vds, within);
        (current, vds, past, at, time)
    })
}

/// Feeds one stored sample into `forward` (`current > 0`) or `reverse`
/// (`current < 0`), computing `time - start` only when the sample conducts
/// beyond `TRANSIENT_RELTOL`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn feed_stored_sample<'a>(
    at: &'a At,
    start: f64,
    time: f64,
    current: f64,
    drain: f64,
    source: f64,
    forward: &mut Frontier<'a>,
    reverse: &mut Frontier<'a>,
) {
    let (sign, target) = if current > 0.0 {
        (1.0, forward)
    } else if current < 0.0 {
        (-1.0, reverse)
    } else {
        return;
    };
    let amperes = sign * current;
    let vds = sign * signoff_numpy::subtract(drain, source);
    let within = TRANSIENT_RELTOL * ((0.0 + drain.abs()) + source.abs()) + 2.0 * VNTOL;
    if vds > within {
        let past = signoff_numpy::subtract(vds, within);
        let rel_time = signoff_numpy::subtract(time, start);
        target.push((amperes, vds, past, at, rel_time));
    }
}

/// Feeds one batch of a stored channel into `forward` and `reverse` in a
/// single pass, skipping samples with zero or NaN current magnitude before
/// reading voltages or times.
#[allow(clippy::too_many_arguments)]
fn feed_stored_batch_both<'a>(
    at: &'a At,
    start: f64,
    times: &[f64],
    current: ChannelCurrent<'_>,
    drain: &[f64],
    source: &[f64],
    forward: &mut Frontier<'a>,
    reverse: &mut Frontier<'a>,
) {
    match current {
        ChannelCurrent::Signed {
            magnitude,
            drain: cd,
            source: cs,
        } if std::ptr::eq(cd.as_ptr(), drain.as_ptr())
            && std::ptr::eq(cs.as_ptr(), source.as_ptr()) =>
        {
            for k in 0..times.len() {
                let mag = magnitude[k];
                if mag == 0.0 || mag.is_nan() {
                    continue;
                }
                let d = drain[k];
                let s = source[k];
                let c = signoff_readings::channel_current(d, s, mag);
                feed_stored_sample(at, start, times[k], c, d, s, forward, reverse);
            }
        }
        _ => {
            for k in 0..times.len() {
                let c = current.at(k);
                if c == 0.0 || c.is_nan() {
                    continue;
                }
                feed_stored_sample(
                    at, start, times[k], c, drain[k], source[k], forward, reverse,
                );
            }
        }
    }
}

/// Feeds one batch of a stored channel for a single `sign` (`1.0` or `-1.0`).
#[allow(clippy::too_many_arguments)]
fn feed_stored_batch_one<'a>(
    at: &'a At,
    start: f64,
    sign: f64,
    times: &[f64],
    current: ChannelCurrent<'_>,
    drain: &[f64],
    source: &[f64],
    frontier: &mut Frontier<'a>,
) {
    match current {
        ChannelCurrent::Signed {
            magnitude,
            drain: cd,
            source: cs,
        } if std::ptr::eq(cd.as_ptr(), drain.as_ptr())
            && std::ptr::eq(cs.as_ptr(), source.as_ptr()) =>
        {
            for k in 0..times.len() {
                let mag = magnitude[k];
                if mag == 0.0 || mag.is_nan() {
                    continue;
                }
                let d = drain[k];
                let s = source[k];
                let c = signoff_readings::channel_current(d, s, mag);
                let signed_c = sign * c;
                if signed_c > 0.0 {
                    let vds = sign * signoff_numpy::subtract(d, s);
                    let within = TRANSIENT_RELTOL * ((0.0 + d.abs()) + s.abs()) + 2.0 * VNTOL;
                    if vds > within {
                        let past = signoff_numpy::subtract(vds, within);
                        let rel_time = signoff_numpy::subtract(times[k], start);
                        frontier.push((signed_c, vds, past, at, rel_time));
                    }
                }
            }
        }
        _ => {
            for k in 0..times.len() {
                let signed_c = sign * current.at(k);
                if signed_c > 0.0 {
                    let d = drain[k];
                    let s = source[k];
                    let vds = sign * signoff_numpy::subtract(d, s);
                    let within = TRANSIENT_RELTOL * ((0.0 + d.abs()) + s.abs()) + 2.0 * VNTOL;
                    if vds > within {
                        let past = signoff_numpy::subtract(vds, within);
                        let rel_time = signoff_numpy::subtract(times[k], start);
                        frontier.push((signed_c, vds, past, at, rel_time));
                    }
                }
            }
        }
    }
}

/// The three `StoredTerminal` references of `line`: `(current, drain, source)`.
fn line_terminals<'a>(
    line: &StoredLine<'a>,
) -> (&'a StoredTerminal, &'a StoredTerminal, &'a StoredTerminal) {
    let terminal =
        |(device, terminal): (usize, usize)| &line.stored.devices[device].terminals[terminal];
    (
        terminal(line.current),
        terminal(line.drain),
        terminal(line.source),
    )
}

/// The points of `line`, a device over a period that names its plot's
/// rows, read of `plots` a batch at a time, borrowed from the map directly:
/// each sample's, as `line_points` takes them of a period held, its time from
/// the period's start, within the transient's tolerance. It holds none of the
/// period's series beyond a batch, and allocates no more for more periods.
fn stored_points<'a>(
    line: &StoredLine<'a>,
    sign: f64,
    plots: &Plots,
    frontier: &mut Frontier<'a>,
) -> Result<(), Raised> {
    let period = plots.period(line.stored)?;
    let start = line.stored.start;
    let triples = [line_terminals(line)];
    period.stream_channels::<Raised>(&triples, |_, times, current, drain, source| {
        feed_stored_batch_one(
            line.at, start, sign, times, current, drain, source, frontier,
        );
        Ok(())
    })
}

/// [`stored_points`] computing both `forward` and `reverse` in a single pass.
fn stored_points_both<'a>(
    line: &StoredLine<'a>,
    plots: &Plots,
    forward: &mut Frontier<'a>,
    reverse: &mut Frontier<'a>,
) -> Result<(), Raised> {
    let period = plots.period(line.stored)?;
    let start = line.stored.start;
    let triples = [line_terminals(line)];
    period.stream_channels::<Raised>(&triples, |_, times, current, drain, source| {
        feed_stored_batch_both(
            line.at, start, times, current, drain, source, forward, reverse,
        );
        Ok(())
    })
}

/// The points of `period` that conduct the way of `sign` beyond its
/// tolerance, as NumPy computed its arrays, each step an array of its own,
/// broadcast as NumPy broadcasts them, its errors among them.
fn array_points<'a>(
    period: &Period<'a>,
    sign: f64,
    sink: &mut impl PointSink<'a>,
) -> Result<(), Raised> {
    let current = period.current.map(|c| sign * c);
    let vds =
        nd::zip(&period.drain_v, &period.source_v, signoff_numpy::subtract)?.map(|v| sign * v);
    // `holding.tolerance(reltol, VOLTS, drain_v, source_v)`: `reltol *
    // (0.0 + |d| + |s|) + 2 * VNTOL`, element by element.
    let total = nd::zip(
        &period.drain_v.map(|d| 0.0 + d.abs()),
        &period.source_v,
        |t, s| t + s.abs(),
    )?;
    let within = total.map(|t| period.reltol * t + 2.0 * VNTOL);
    let conducting = current.map(|c| c > 0.0);
    let beyond = nd::zip(&vds, &within, |v, w| v > w)?;
    let both = nd::zip(&conducting, &beyond, |a, b| a && b)?;
    for k in nd::flatnonzero(&both) {
        // `float(current[k])`, `float(vds[k])`, `float(vds[k] -
        // within[k])` and `float(period.times[k])`, in turn.
        let amperes = current.row(k)?.float()?;
        let row = vds.row(k)?;
        let volts = row.float()?;
        let past = nd::zip(&row, &within.row(k)?, signoff_numpy::subtract)?.float()?;
        let time_s = period.times.row(k)?.float()?;
        sink.push_point((amperes, volts, past, period.at, time_s));
    }
    Ok(())
}

/// The times at which a device conducts one way, from its drain to its
/// source (`sign` 1) or back (-1), in the direction of its V_DS beyond its
/// tolerance, each the most |V_DS| beyond its tolerance of all those at its
/// current or more, as NumPy computed each period's arrays, its errors
/// among them (hot_carriers.py's `frontier`).
pub fn frontier(periods: &[Period<'_>], sign: f64) -> Result<Vec<HotCarrierPoint>, Raised> {
    let mut found = Frontier::default();
    for period in periods {
        held_points(period, sign, &mut found)?;
    }
    found.finish()
}

/// `frontier` of `read`, each period held or named in its plot, the
/// latter read of `plots`, the electromigration pool's results (`stored_points`),
/// in their order, so that the points are those of the periods held whole
/// in the same order.
pub fn frontier_of(
    read: &[Read<'_>],
    sign: f64,
    plots: &Plots,
) -> Result<Vec<HotCarrierPoint>, Raised> {
    let mut found = Frontier::default();
    for period in read {
        match period {
            Read::Held(period) => held_points(period, sign, &mut found)?,
            Read::Stored(line) => stored_points(line, sign, plots, &mut found)?,
        }
    }
    found.finish()
}

/// Both `forward` (`sign = 1.0`) and `reverse` (`sign = -1.0`) frontiers of
/// `read` computed in a single pass when every held period is one-dimensional;
/// falls back to forward-then-reverse passes if any held period uses the
/// exceptional multi-dimensional array path so forward errors still precede
/// reverse errors across periods.
fn both_frontiers_of(
    read: &[Read<'_>],
    plots: &Plots,
) -> Result<(Vec<HotCarrierPoint>, Vec<HotCarrierPoint>), Raised> {
    let all_1d = read.iter().all(|entry| match entry {
        Read::Held(period) => one_dimensional(period).is_some(),
        Read::Stored(_) => true,
    });
    if !all_1d {
        return Ok((
            frontier_of(read, 1.0, plots)?,
            frontier_of(read, -1.0, plots)?,
        ));
    }
    let mut forward = Frontier::default();
    let mut reverse = Frontier::default();
    for period in read {
        match period {
            Read::Held(period) => {
                let n = one_dimensional(period).expect("checked 1D above");
                line_points_both(period, n, &mut forward, &mut reverse);
            }
            Read::Stored(line) => stored_points_both(line, plots, &mut forward, &mut reverse)?,
        }
    }
    Ok((forward.finish()?, reverse.finish()?))
}

/// The points of `period`, held, that conduct the way of `sign` beyond its
/// tolerance, added to `frontier`.
fn held_points<'a>(
    period: &Period<'a>,
    sign: f64,
    frontier: &mut Frontier<'a>,
) -> Result<(), Raised> {
    match one_dimensional(period) {
        Some(n) => line_points(period, sign, n, frontier),
        None => array_points(period, sign, frontier)?,
    }
    Ok(())
}

/// Of a way's frontier, the last of its points at `floor_ua` or above
/// (hot_carriers.py's `worst`).
pub fn worst(way: &[HotCarrierPoint], floor_ua: f64) -> Option<&HotCarrierPoint> {
    way.iter().rfind(|p| p.current_ua >= floor_ua)
}

/// A finding of `item` at `point`, its |V_DS| held to `limit_v`; 0 where
/// there is none (hot_carriers.py's `held`).
pub fn held(item: &str, point: Option<&HotCarrierPoint>, limit_v: f64) -> HotCarrierFinding {
    let mut found = HotCarrierFinding {
        item: item.to_string(),
        limit: limit_v,
        ..Default::default()
    };
    let Some(point) = point else {
        return found;
    };
    let holds = signoff_holding::held(&point.volts, limit_v, &point.beyond_v)
        .unwrap_or_else(|never: Infallible| match never {});
    found.value = point.volts;
    found.beyond_v = point.beyond_v;
    found.ratio = holds.ratio;
    found.over = holds.over;
    found.current_ua = point.current_ua;
    found.state = point.state.clone();
    found.condition = point.condition.clone();
    found.time_s = point.time_s;
    found
}

/// 14.1.4.1 a's finding of `device` (hot_carriers.py's `drain_finding`):
/// Python's `max` of the two ways' worst by how far beyond, the first of
/// two as far.
pub fn drain_finding(device: &HotCarrierDevice, limit_v: f64, item: &str) -> HotCarrierFinding {
    let found: Vec<&HotCarrierPoint> = [
        worst(&device.forward, device.floor_ua),
        worst(&device.reverse, device.floor_ua),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut most: Option<&HotCarrierPoint> = None;
    for point in found {
        if most.is_none_or(|m| point.beyond_v > m.beyond_v) {
            most = Some(point);
        }
    }
    held(item, most, limit_v)
}

/// 14.1.4.1 e's finding of `device`, an NMOS (hot_carriers.py's
/// `bidirectional_finding`): Python's `min` of the two ways' worst, the
/// first of two as far.
pub fn bidirectional_finding(
    device: &HotCarrierDevice,
    limit_v: f64,
    item: &str,
) -> HotCarrierFinding {
    let forward = worst(&device.forward, device.floor_ua);
    let reverse = worst(&device.reverse, device.floor_ua);
    let (Some(forward), Some(reverse)) = (forward, reverse) else {
        return held(item, None, limit_v);
    };
    let least = if reverse.beyond_v < forward.beyond_v {
        reverse
    } else {
        forward
    };
    held(item, Some(least), limit_v)
}

/// The MOSFETs of `devices`, each with its index, as an item names it and
/// its MOSFET, in their order (hot_carriers.py's `mosfets`).
pub fn mosfets(devices: &[Placed]) -> Vec<(usize, String, &Mosfet)> {
    devices
        .iter()
        .enumerate()
        .filter_map(|(k, placed)| match &placed.device.kind {
            Some(device::Kind::Mosfet(m)) => Some((
                k,
                signoff_items::device(&placed.instances, &placed.device.name),
                &**m,
            )),
            _ => None,
        })
        .collect()
}

/// How many levels of modules within modules `stated` enters: the Python's
/// walk recursed a generator's frame a level, to Python's recursion limit
/// of 1,000 frames, those of its callers among them, so that a deep enough
/// chain ended it in a RecursionError at a depth that its callers' frames
/// move. The walk refuses a module this many levels below the top, by its
/// own count, at the same depth from every caller, as the drawing program
/// and the symmetry check's walk do (symmetry/names.rs's `LEVELS`), as no
/// circuit nests so deep: a hierarchy of 300 to the Python's limit, which
/// it walked, is refused.
pub const LEVELS: usize = 300;

/// A module of `stated`'s walk: its message, the path of the instances
/// that place it, its next instance to walk, how many statements the walk
/// had found when it entered it, and how many levels its instances' walks
/// went below it.
struct Walking<'p> {
    module: &'p circuit_rust_proto::ledare::Module,
    path: Vec<String>,
    next: usize,
    stated: usize,
    below: usize,
}

/// Each MOSFET that a module of `package` states aging-critical, module
/// `top`'s and those of the modules that it places, at every level, as an
/// item names it, walked depth first with a stack: a KeyError of a module
/// that the package lacks; the RecursionError of a cycle, on which the
/// Python recursed without end, or of a module `LEVELS` below the top, of
/// SPICE text too; and
/// a module whose walk stated nothing walked once, as it states nothing
/// again where its levels below fit within `LEVELS`, so that a block that
/// places a block many times, at many levels, is walked in the time of its
/// modules, not of its placements, the first refusal still the first
/// (hot_carriers.py's `stated`).
pub fn stated(package: &Package, top: &str) -> Result<HashSet<String>, Raised> {
    let (all, _) = stated_with_origin(package, top)?;
    Ok(all)
}

/// As [`stated`], also returning the subset of aging-critical MOSFETs whose
/// `AgingCritical` intent was stated inside a placed child module or its
/// descendants (depth >= 1), rather than solely in `top` (depth 0).
pub fn stated_with_origin(
    package: &Package,
    top: &str,
) -> Result<(HashSet<String>, HashSet<String>), Raised> {
    let modules = modules(package);
    let first = *modules.get(top).ok_or_else(|| Raised::key(top))?;
    let mut found = HashSet::new();
    let mut from_child = HashSet::new();
    // How many statements the walk has found, one of each that it reads.
    let mut statements = 0usize;
    fn enter(
        module: &circuit_rust_proto::ledare::Module,
        path: &[String],
        found: &mut HashSet<String>,
        from_child: &mut HashSet<String>,
        statements: &mut usize,
    ) {
        let Some(netlist) = module_netlist(module) else {
            return;
        };
        for c in &netlist.intents {
            if let Some(circuit_rust_proto::ledare::intent::Kind::AgingCritical(stated)) = &c.kind {
                let item = signoff_items::device(path, &stated.device);
                if !path.is_empty() {
                    from_child.insert(item.clone());
                }
                found.insert(item);
                *statements += 1;
            }
        }
    }
    if module_netlist(first).is_none() {
        // SPICE text states nothing.
        return Ok((found, from_child));
    }
    let mut active: HashSet<*const circuit_rust_proto::ledare::Module> = HashSet::new();
    let mut empty: HashMap<*const circuit_rust_proto::ledare::Module, usize> = HashMap::new();
    let mut stack: Vec<Walking<'_>> = Vec::new();
    let mut entering = Some(Walking {
        module: first,
        path: Vec::new(),
        next: 0,
        stated: 0,
        below: 0,
    });
    loop {
        if let Some(walking) = entering.take() {
            if stack.len() >= LEVELS || !active.insert(std::ptr::from_ref(walking.module)) {
                return Err(Raised::recursion());
            }
            enter(
                walking.module,
                &walking.path,
                &mut found,
                &mut from_child,
                &mut statements,
            );
            stack.push(walking);
        }
        let level = stack.len();
        let Some(walking) = stack.last_mut() else {
            return Ok((found, from_child));
        };
        let instances = netlist(walking.module).map_or(&[][..], |n| &n.instances[..]);
        let Some(inner) = instances.get(walking.next) else {
            let done = stack.pop().expect("the module on top");
            active.remove(&std::ptr::from_ref(done.module));
            if statements == done.stated {
                empty.insert(std::ptr::from_ref(done.module), done.below);
            }
            if let Some(parent) = stack.last_mut() {
                parent.below = parent.below.max(done.below + 1);
            }
            continue;
        };
        walking.next += 1;
        let child = *modules
            .get(inner.module.as_str())
            .ok_or_else(|| Raised::key(&inner.module))?;
        if module_netlist(child).is_none() {
            // SPICE text states nothing, and places nothing to walk; but the
            // Python entered it, a level of its own, refused `LEVELS` below
            // the top as any module is, and counted in its parent's levels
            // below, which a memo of an empty subtree compares.
            if level >= LEVELS {
                return Err(Raised::recursion());
            }
            walking.below = walking.below.max(1);
            continue;
        }
        // A module that stated nothing states nothing again, where its
        // levels below fit within `LEVELS` here.
        if let Some(&below) = empty.get(&std::ptr::from_ref(child))
            && level + below < LEVELS
        {
            walking.below = walking.below.max(below + 1);
            continue;
        }
        let mut path = walking.path.clone();
        path.push(inner.name.clone());
        entering = Some(Walking {
            module: child,
            path,
            next: 0,
            stated: statements,
            below: 0,
        });
    }
}

/// The netlist of `module` where its body is one: SPICE text states
/// nothing, and places nothing that the walk enters.
fn module_netlist(
    module: &circuit_rust_proto::ledare::Module,
) -> Option<&circuit_rust_proto::ledare::Netlist> {
    match &module.body {
        Some(circuit_rust_proto::ledare::module::Body::Netlist(n)) => Some(n),
        _ => None,
    }
}

/// `field`'s figure of `limits`, or why the source gives none
/// (hot_carriers.py's `_figure`).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Figure(f64),
    Unchecked(String),
}

pub fn figure(limits: &HotCarrierFigures, field: &str) -> Found<Value> {
    let unset = HotCarrierFigure::default();
    let found = if field == FRACTION {
        limits.drain.as_option()
    } else {
        limits.current.as_option()
    }
    .unwrap_or(&unset);
    match (&found.figure, field == FRACTION) {
        (Some(Figure::Unchecked(u)), _) => Ok(Value::Unchecked(u.reason.clone())),
        (Some(Figure::Fraction(f)), true) => Ok(Value::Figure(*f)),
        (Some(Figure::PerSquare(q)), false) => {
            Ok(Value::Figure(quantity::value_in(q, "nA").map_err(|e| {
                Raised::new(Class::QuantityError, e.to_string())
            })?))
        }
        _ => Err(Fault::Reported(format!(
            "the PDK's answer gives no {field} figure, nor why (signoff.{HAZARD})"
        ))),
    }
}

fn volts_of(figure: &VoltageFigure) -> Found<f64> {
    let unset = quantity_rust_proto::ledare::Quantity::default();
    let at_most = match &figure.figure {
        Some(VoltageFigureKind::AtMost(q)) => &**q,
        _ => &unset,
    };
    Ok(quantity::value_in(at_most, "V")
        .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))?)
}

/// Populates `device`'s findings from its completed `forward` and `reverse`
/// frontiers against `pdk`, `fraction`, `per_square`, and `aging_critical`.
fn populate_findings<E>(
    device: &mut HotCarrierDevice,
    mosfet: &Mosfet,
    pdk: &Pdk,
    fraction: &Value,
    per_square: &Value,
    aging_critical: &HashSet<String>,
) -> Result<(), Fault<E>> {
    let item = device.device.clone();
    let drain = drain_figure(pdk, mosfet).map_err(Fault::lift)?;
    let mut reasons: Vec<&str> = Vec::new();
    if let Drain::Unchecked(unchecked) = &drain {
        reasons.push(&unchecked.reason);
    }
    if let Value::Unchecked(reason) = fraction {
        reasons.push(reason);
    }
    if let Value::Unchecked(reason) = per_square {
        reasons.push(reason);
    }
    let mut named = vec![DRAIN];
    if device.kind == "nmos" {
        named.push(BIDIRECTIONAL);
    }
    if aging_critical.contains(&item) {
        // b's measure is a's, of the devices that the block states.
        named.push(AGING_CRITICAL);
    }
    for name in named {
        let words = signoff_checks::item_keys::format_hot_carrier_item(&item, name);
        let finding = if !reasons.is_empty() {
            HotCarrierFinding {
                item: words,
                unchecked: reasons.join("; "),
                ..Default::default()
            }
        } else {
            let (Drain::Figure(at_most), Value::Figure(fraction), Value::Figure(per_square)) =
                (&drain, fraction, per_square)
            else {
                unreachable!("figures where no reason is given");
            };
            device.floor_ua = per_square * 1e-3 * squares(mosfet)?;
            let limit = fraction * volts_of(at_most).map_err(Fault::lift)?;
            if name == BIDIRECTIONAL {
                bidirectional_finding(device, limit, &words)
            } else {
                drain_finding(device, limit, &words)
            }
        };
        let slot = match name {
            DRAIN => &mut device.drain,
            BIDIRECTIONAL => &mut device.bidirectional,
            _ => &mut device.aging_critical,
        };
        *slot = buffa::MessageField::some(finding);
    }
    Ok(())
}

/// Builds the metadata header of a least-length MOSFET `HotCarrierDevice`.
fn device_header(
    placed: &Placed,
    item: &str,
    mosfet: &Mosfet,
    squares_of: f64,
) -> HotCarrierDevice {
    let (instance, local_device) = match placed.instances.split_first() {
        Some((first, rest)) => (
            first.clone(),
            signoff_items::device(rest, &placed.device.name),
        ),
        None => (String::new(), String::new()),
    };
    HotCarrierDevice {
        device: item.to_string(),
        device_class: mosfet.device_class.clone(),
        kind: kind(mosfet).to_string(),
        length_um: python_int::true_division(i128::from(mosfet.length_nm), 1000),
        width_um: squares_of * (mosfet.length_nm as f64) / 1000.0,
        instance,
        local_device,
        ..Default::default()
    }
}

/// Each MOSFET of `devices` at its class's least length, with its findings
/// against `limits`, from `readings` at the DC states `states` and over
/// the activities' periods, in the order of `devices`, those that
/// `aging_critical` names with b's too; and how many are longer
/// (hot_carriers.py's `device_findings`).
pub fn device_findings<E>(
    pdk: &Pdk,
    limits: &HotCarrierFigures,
    devices: &[Placed],
    readings: &HotReadings<'_, E>,
    states: &[String],
    aging_critical: &HashSet<String>,
) -> Result<(Vec<HotCarrierDevice>, i32), Fault<E>> {
    let fraction = figure(limits, FRACTION).map_err(Fault::lift)?;
    let per_square = figure(limits, CURRENT).map_err(Fault::lift)?;
    let all_stored = !readings.channels.is_empty()
        && readings
            .channels
            .iter()
            .all(|(_, ch)| matches!(ch.times, Values::Stored(_, None)));
    if !all_stored {
        let mut found = Vec::new();
        let mut longer = 0i32;
        for (k, item, mosfet) in mosfets(devices) {
            if mosfet.length_nm > least_nm(pdk, mosfet).map_err(Fault::lift)? {
                longer += 1;
                continue;
            }
            let squares_of = squares(mosfet)?;
            let mut device = device_header(&devices[k], &item, mosfet, squares_of);
            let mut read = Vec::new();
            for unit in &devices[k].units {
                read.extend(periods(unit, &item, readings, states)?);
            }
            let (forward, reverse) = both_frontiers_of(&read, readings.plots)?;
            device.forward = forward;
            device.reverse = reverse;
            populate_findings(
                &mut device,
                mosfet,
                pdk,
                &fraction,
                &per_square,
                aging_critical,
            )?;
            found.push(device);
        }
        return Ok((found, longer));
    }

    // Session-first, batch-major scan across all stored channel periods:
    // keeps at most one session file mapped at a time (releasing each plot
    // after the last period referencing it finishes) and computes forward and
    // reverse frontiers together in one sequential pass per batch.
    struct Pending<'a, 'm> {
        device: HotCarrierDevice,
        mosfet: &'m Mosfet,
        /// Of each of its units, its channel over each period.
        stored: Vec<Vec<StoredLine<'a>>>,
        forward: Frontier<'a>,
        reverse: Frontier<'a>,
    }

    let mut pending: Vec<Pending<'_, '_>> = Vec::new();
    let mut longer = 0i32;
    let mut deferred_error: Option<Fault<E>> = None;

    for (k, item, mosfet) in mosfets(devices) {
        let least = match least_nm(pdk, mosfet) {
            Ok(v) => v,
            Err(err) => {
                deferred_error = Some(err.lift());
                break;
            }
        };
        if mosfet.length_nm > least {
            longer += 1;
            continue;
        }
        let squares_of = match squares(mosfet) {
            Ok(v) => v,
            Err(err) => {
                deferred_error = Some(err.into());
                break;
            }
        };
        let mut forward = Frontier::default();
        let mut reverse = Frontier::default();
        let mut stored = Vec::with_capacity(devices[k].units.len());
        let mut held_error: Option<Fault<E>> = None;
        for unit in &devices[k].units {
            let read = match periods(unit, &item, readings, states) {
                Ok(v) => v,
                Err(err) => {
                    held_error = Some(err);
                    break;
                }
            };
            let mut lines = Vec::with_capacity(readings.channels.len());
            for entry in read {
                match entry {
                    Read::Held(period) => {
                        if let Some(n) = one_dimensional(&period) {
                            line_points_both(&period, n, &mut forward, &mut reverse);
                        } else if let Err(err) = array_points(&period, 1.0, &mut forward)
                            .and_then(|()| array_points(&period, -1.0, &mut reverse))
                        {
                            held_error = Some(err.into());
                            break;
                        }
                    }
                    Read::Stored(line) => lines.push(line),
                }
            }
            if held_error.is_some() {
                break;
            }
            stored.push(lines);
        }
        if let Some(err) = held_error {
            deferred_error = Some(err);
            break;
        }
        let device = device_header(&devices[k], &item, mosfet, squares_of);
        pending.push(Pending {
            device,
            mosfet,
            stored,
            forward,
            reverse,
        });
    }

    // Each unit of each device, the device's place and its own, in order.
    let units: Vec<(usize, usize)> = pending
        .iter()
        .enumerate()
        .flat_map(|(at, device)| (0..device.stored.len()).map(move |unit| (at, unit)))
        .collect();
    let mut active_len = pending.len();
    let mut first_device_error: Option<(usize, Raised)> = None;
    if active_len > 0 {
        let period_count = pending[0].stored[0].len();
        let mut triples = Vec::with_capacity(units.len());
        for p in 0..period_count {
            if active_len == 0 {
                break;
            }
            let at = pending[0].stored[0][p].at;
            let stored = pending[0].stored[0][p].stored;
            triples.clear();
            for &(dev, unit) in units.iter().take_while(|(dev, _)| *dev < active_len) {
                triples.push(line_terminals(&pending[dev].stored[unit][p]));
            }
            let step_result: Result<(), Raised> = (|| {
                let period = readings.plots.period(stored)?;
                let start = stored.start;
                if let Some((bad_idx, err)) = period.stream_channels_prefix::<Raised>(
                    &triples,
                    |idx, times, current, drain, source| {
                        let dev = &mut pending[units[idx].0];
                        feed_stored_batch_both(
                            at,
                            start,
                            times,
                            current,
                            drain,
                            source,
                            &mut dev.forward,
                            &mut dev.reverse,
                        );
                        Ok(())
                    },
                )? {
                    // Preserve strict device-order error precedence: record
                    // the failure of `bad_idx`'s device and keep only strictly earlier
                    // devices active in later periods.
                    active_len = units[bad_idx].0;
                    first_device_error = Some((active_len, err));
                }
                Ok(())
            })();
            // Keep at most one session mapping resident at a time: retain the
            // cache entry only when the step succeeded, more devices remain
            // active, and the immediately following period reads the exact
            // same file.
            let keep_for_next = step_result.is_ok() && active_len > 0 && p + 1 < period_count && {
                let next = pending[0].stored[0][p + 1].stored;
                (next.results, next.session.as_str(), next.plot.as_str())
                    == (
                        stored.results,
                        stored.session.as_str(),
                        stored.plot.as_str(),
                    )
            };
            if !keep_for_next {
                readings.plots.release(stored);
            }
            if let Err(err) = step_result {
                // A period-level or streaming error hits device 0 before any
                // later device can be inspected.
                first_device_error = Some((0, err));
                active_len = 0;
                break;
            }
        }
    }

    let mut found = Vec::with_capacity(active_len);
    for mut dev in pending.into_iter().take(active_len) {
        dev.device.forward = dev.forward.finish()?;
        dev.device.reverse = dev.reverse.finish()?;
        populate_findings(
            &mut dev.device,
            dev.mosfet,
            pdk,
            &fraction,
            &per_square,
            aging_critical,
        )?;
        found.push(dev.device);
    }
    if let Some((_, err)) = first_device_error {
        return Err(err.into());
    }
    if let Some(err) = deferred_error {
        return Err(err);
    }
    Ok((found, longer))
}

/// The fields of `device`'s findings that the figures hold, each both:
/// a's, of an NMOS, e's, and, of a stated device, b's (hot_carriers.py's
/// `held_by`), of an unset `drain` its default, as Python's read of it is.
pub fn held_names(device: &HotCarrierDevice) -> Vec<&'static str> {
    let unset = HotCarrierFinding::default();
    let mut found = vec![("drain", device.drain.as_option().unwrap_or(&unset))];
    if let Some(finding) = device.bidirectional.as_option() {
        found.push(("bidirectional", finding));
    }
    if let Some(finding) = device.aging_critical.as_option() {
        found.push(("aging_critical", finding));
    }
    found
        .into_iter()
        .filter(|(_, f)| f.unchecked.is_empty())
        .map(|(name, _)| name)
        .collect()
}

/// The findings of `device` that the figures hold (hot_carriers.py's
/// `held_by`), by their fields.
fn held_by(device: &mut HotCarrierDevice) -> Vec<&mut HotCarrierFinding> {
    let HotCarrierDevice {
        drain,
        bidirectional,
        aging_critical,
        ..
    } = device;
    let mut found = vec![drain.get_or_insert_default()];
    for field in [bidirectional, aging_critical] {
        if let Some(finding) = field.as_option_mut() {
            found.push(finding);
        }
    }
    found.retain(|f| f.unchecked.is_empty());
    found
}

/// The field of `answer`'s oneof that it sets, by its name; None where it
/// sets none.
fn answer_kind(answer: &HotCarriers) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// Whether `limits` sets none of its fields, as `ListFields()` finds none:
/// a field added to the schema fails to compile here until it is judged.
fn no_figures(limits: &HotCarrierFigures) -> bool {
    let HotCarrierFigures {
        drain,
        current,
        __buffa_unknown_fields: _,
    } = limits;
    !drain.is_set() && !current.is_set()
}

/// The answers filled from Ledare's estimates, as an answers file keeps
/// them: the catalogue, and the hazard of each fill, in their order.
pub struct Filled<'a> {
    pub answers: &'a HazardAnswers,
    pub hazards: Vec<&'a str>,
}

/// Where the check reads late what hot_carriers.py read only where it
/// measured, as a sweep or a test may build it in process: the pool's part
/// (`pool`), the block under test (`dut`), the channels of the check's own
/// pool (`channels`), with what fetches a series of them that they don't
/// hold, and the whole record of the `k`th fill (`record`),
/// where the Python put it in words (check_estimates.py's `Fill.words`).
pub struct Late<P, D, C, R> {
    pub pool: P,
    pub dut: D,
    pub channels: C,
    pub record: R,
}

/// The report that `target`'s action writes of the circuit `package`,
/// whose spec and pool it reads in `readings`, on `pdk`, whose answers,
/// filled from Ledare's estimates, are `filled`, what it reads late read
/// where it reads it by `late`, a period of channels that names its plot's
/// rows read of `plots`, the electromigration pool's results (hot_carriers.py's
/// `measure_target`, whose docstring says what it records and when).
#[allow(clippy::too_many_arguments)]
pub fn measure_target<'d, E, P, D, C, G, R>(
    package: &Package,
    pdk: &Pdk,
    filled: &Filled<'_>,
    readings: &PoolReadings,
    late: Late<P, D, C, R>,
    target: &str,
    plots: &Plots,
) -> Result<HotCarriersReport, Fault<E>>
where
    P: FnOnce() -> Result<PoolPart, Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
    C: FnOnce() -> Result<(Dict<At, Channels>, G), Fault<E>>,
    G: Fn(usize) -> Result<Nd<f64>, Fault<E>>,
    R: Fn(usize) -> Result<EstimatedFigure, Fault<E>>,
{
    let readings = Readings(readings);
    let mut report = HotCarriersReport {
        cell: package.top.clone(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let declared = pool_measuring::declared(&readings);
    report.declared = declared.declared.clone();
    report.no_operating_point = declared.no_operating_point.clone();
    report.no_activity = declared.no_activity.clone();
    let empty = HotCarriers::default();
    let answer = filled.answers.hot_carriers.as_option().unwrap_or(&empty);
    report.mosfets = pool_measuring::count(package, &[circuit::devices::Kind::Mosfet])?.int32()?;
    let reason = match &answer.answer {
        Some(Answer::Unchecked(u)) => u.reason.as_str(),
        _ => "",
    };
    let (unanswered, why) = pool_measuring::unchecked(
        &declared,
        readings.given(),
        &pdk.name,
        answer_kind(answer),
        reason,
        target,
        report.mosfets != 0,
    );
    report.unanswered = unanswered;
    report.unchecked = why;
    if !report.unchecked.is_empty() {
        return Ok(report);
    }
    let unset = HotCarrierFigures::default();
    let limits = match &answer.answer {
        Some(Answer::Limits(limits)) => &**limits,
        _ => &unset,
    };
    report.source = answer.source.clone();
    report.guideline = answer.guideline;
    match measured(
        &mut report,
        package,
        pdk,
        filled,
        answer,
        limits,
        &readings,
        late,
        target,
        plots,
    ) {
        Ok(()) => Ok(report),
        Err(Fault::Reported(words)) => {
            // What the block's use, its circuit or the PDK's answer gives
            // the check that it can't take.
            report.devices.clear();
            report.estimated.clear();
            report.error = words;
            Ok(report)
        }
        Err(other) => Err(other),
    }
}

/// `measure_target`'s measuring, within its `try`, into `report`.
#[allow(clippy::too_many_arguments)]
fn measured<'d, E, P, D, C, G, R>(
    report: &mut HotCarriersReport,
    package: &Package,
    pdk: &Pdk,
    filled: &Filled<'_>,
    answer: &HotCarriers,
    limits: &HotCarrierFigures,
    readings: &Readings<'_>,
    late: Late<P, D, C, R>,
    target: &str,
    plots: &Plots,
) -> Result<(), Fault<E>>
where
    P: FnOnce() -> Result<PoolPart, Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
    C: FnOnce() -> Result<(Dict<At, Channels>, G), Fault<E>>,
    G: Fn(usize) -> Result<Nd<f64>, Fault<E>>,
    R: Fn(usize) -> Result<EstimatedFigure, Fault<E>>,
{
    let kind = answer_kind(answer);
    let empty = kind == Some("limits") && no_figures(limits);
    figures::required(&pdk.name, HAZARD, kind, empty).map_err(Fault::Reported)?;
    for field in [FRACTION, CURRENT] {
        if let Value::Figure(value) = figure(limits, field).map_err(Fault::lift)? {
            if field == FRACTION {
                report.fraction = value;
            } else {
                report.na_per_square = value;
            }
        }
    }
    if report.mosfets == 0 {
        // Nothing at risk, and so nothing to read or simulate, once the
        // answer is one that the check can hold.
        return Ok(());
    }
    report.states = readings.states().into_iter().map(str::to_string).collect();
    report.activities = readings
        .activities()
        .into_iter()
        .map(str::to_string)
        .collect();
    let devices = signoff_devices::flat_devices(&*(late.dut)()?)?;
    let (named, from_child) = stated_with_origin(package, &package.top)?;
    report.aging_critical = mosfets(&devices)
        .into_iter()
        .map(|(_, item, _)| item)
        .filter(|item| named.contains(item))
        .collect();
    let tech = tech::Tech::new(pdk.clone()).map_err(signoff_readings::tech_failure)?;
    let conditions = readings.conditions(&tech, target, pdk)?;
    report.conditions = described(&conditions);
    // The pool's part, its currents then its voltages, as the Python read
    // them, then the channels.
    let part = (late.pool)()?;
    signoff_readings::pool_part(&part)?;
    let PoolPart {
        file,
        read,
        error,
        failure,
        failure_type,
        voltages,
        currents,
    } = part;
    let currents = signoff_readings::currents(PoolPart {
        file,
        read,
        error: error.clone(),
        failure: failure.clone(),
        failure_type: failure_type.clone(),
        voltages: Vec::new(),
        currents,
    })?;
    let volts = signoff_readings::voltages(PoolPart {
        file,
        read,
        error,
        failure,
        failure_type,
        voltages,
        currents: Vec::new(),
    })?;
    let (channels, fetch) = (late.channels)()?;
    let held: Vec<(&At, &Voltages)> = currents
        .iter()
        .filter_map(|(at, found)| match found {
            Currents::Held(values) => Some((at, values)),
            Currents::Cycled(_) => None,
        })
        .collect();
    let hot = HotReadings {
        currents: held,
        voltages: &volts.states,
        channels: &channels,
        fetch: &fetch,
        plots,
    };
    let names = volts.names();
    let channel_names = channels.iter().next().map(|(_, found)| {
        let names = found.amperes.iter().map(|(name, _)| name.clone());
        names.collect::<Vec<String>>()
    });
    let named_by = if names.is_empty() {
        channel_names.unwrap_or_default()
    } else {
        names
    };
    let devices = signoff_devices::with_units(devices, named_by.iter());
    let (mut found, longer) = device_findings(pdk, limits, &devices, &hot, &report.states, &named)?;
    for device in &mut found {
        if device.instance.is_empty() {
            continue;
        }
        if let Some(target) = readings.0.children.get(&device.instance) {
            device.child = target.clone();
        }
        if let Some(field) = readings.0.child_fields.get(&device.instance) {
            device.field = field.clone();
        }
        device.aging_critical_from_child = from_child.contains(&device.device);
    }
    report.longer = longer;
    report.devices = found;
    for (k, hazard) in filled.hazards.iter().enumerate() {
        if *hazard != HAZARD {
            continue;
        }
        let rest = report
            .devices
            .iter_mut()
            .map(|d| held_by(d).len())
            .sum::<usize>();
        let mut words = (late.record)(k)?;
        words.held = i32::try_from(rest)
            .map_err(|_| Raised::new(Class::ValueError, format!("Value out of range: {rest}")))?;
        for device in report.devices.iter_mut() {
            for finding in held_by(device) {
                finding.estimates.push(words.estimate.clone());
            }
        }
        report.estimated.push(words);
    }
    Ok(())
}

#[cfg(test)]
#[path = "hot_carriers_tests.rs"]
mod tests;
