// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A source's waveform in a transient analysis, `transient = pulse(...)` or
//! `transient = piecewise_linear([...])` (format.proto's `Source`): the words and
//! keywords that the reader takes and the printer writes, and the
//! expressions of a source, which the checker types, the runner evaluates
//! and the hooks' file keeps, stated once, so that a kind of waveform added
//! later reaches each of them.

use crate::model::{Expression, PiecewiseLinear, Pulse, Source, source};

/// The word of a pulse, which a source's `transient` calls.
pub const PULSE: &str = "pulse";

/// A pulse's keywords after its two levels, `initial` and `pulsed`, which
/// it takes by position: its times, each in s and each written, in its
/// signature's order, SPICE's and parts.py's.
pub const PULSE_TIMES: [&str; 5] = ["delay", "rise", "fall", "width", "period"];

/// The word of a piecewise linear waveform, which a source's `transient`
/// calls with its points, a list of (time, value) pairs.
pub const PIECEWISE_LINEAR: &str = "piecewise_linear";

/// The words of a source's `transient`.
pub const TRANSIENTS: &[&str] = &[PULSE, PIECEWISE_LINEAR];

/// A pulse's levels, `initial` and `pulsed`, in its source's unit.
pub fn pulse_levels(pulse: &Pulse) -> [&Expression; 2] {
    [&pulse.initial, &pulse.pulsed]
}

/// A pulse's times, each with its keyword, in `PULSE_TIMES`' order.
pub fn pulse_times(pulse: &Pulse) -> [(&'static str, &Expression); 5] {
    let [delay, rise, fall, width, period] = PULSE_TIMES;
    [
        (delay, &pulse.delay),
        (rise, &pulse.rise),
        (fall, &pulse.fall),
        (width, &pulse.width),
        (period, &pulse.period),
    ]
}

/// A piecewise linear waveform's points, each its time and its value, in
/// their order.
pub fn piecewise_linear_points(waveform: &PiecewiseLinear) -> Vec<(&Expression, &Expression)> {
    waveform
        .points
        .iter()
        .map(|point| (&*point.time, &*point.value))
        .collect()
}

/// Each expression of `source` that is set, in the order of its file: its
/// DC value, its AC magnitude and phase and its transient's.
pub fn source_values(source: &Source) -> Vec<&Expression> {
    let mut values: Vec<&Expression> = [&source.dc, &source.ac, &source.ac_phase]
        .into_iter()
        .filter_map(|expression| expression.as_option())
        .collect();
    match &source.transient {
        Some(source::Transient::Pulse(pulse)) => {
            let set = [
                &pulse.initial,
                &pulse.pulsed,
                &pulse.delay,
                &pulse.rise,
                &pulse.fall,
                &pulse.width,
                &pulse.period,
            ];
            values.extend(
                set.into_iter()
                    .filter_map(|expression| expression.as_option()),
            );
        }
        Some(source::Transient::PiecewiseLinear(waveform)) => {
            for point in &waveform.points {
                values.extend(
                    [&point.time, &point.value]
                        .into_iter()
                        .filter_map(|expression| expression.as_option()),
                );
            }
        }
        None => {}
    }
    values
}
