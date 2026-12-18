// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check's channels as its readings give them
//! (channel_readings.py's `ChannelReadings.channels`): each activity's
//! period at each condition, its times, and each MOSFET's current through
//! its channel and its terminals' voltages, by its name in the block's flat
//! netlist; or what reading the activity channels failed with, which the
//! readings record, raised of its class and in its words.

use std::collections::HashMap;
use std::rc::Rc;

use channel_readings_rust_proto::ledare::HotCarriersReadings;
use channels_part_rust_proto::ledare::ChannelsPart;
use channels_part_rust_proto::ledare::channels_part::Array;
use readings_rust_proto::ledare::pool_readings::Stored;
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use signoff_devices::series::Series;
use signoff_readings::{At, Class, Dict, Raised};

use crate::Nd;

/// A period of an activity (channel_values.py's `Channels`): at each of
/// `times`, in seconds, each MOSFET's current through its channel,
/// positive from its drain to its source (`amperes`), and its terminals'
/// voltages (`volts`), each held or where the check fetches it.
#[derive(Clone, Debug, PartialEq)]
pub struct Channels {
    pub times: Values,
    pub amperes: Dict<String, Values>,
    pub volts: Dict<String, Dict<String, Values>>,
}

/// A series of a period's: held, of one dimension as a file's readings
/// hold it, or of its shape as a sweep's in process gave it to the
/// program apart (`of_part`); or, of channels read in process by the
/// binding, the index of its array among the caller's, which the check
/// fetches where it reads it, one device's at a time, so that no copy of
/// them all is held (`HotReadings::fetch`); or, of a period that names its
/// plot's rows (readings.proto's `Stored`), that period and the series'
/// place in it, its device's index and its terminal's, or none of its
/// times, which the check reads of the plot a batch at a time where it
/// reads them (`frontier_of`), so that it holds no period's series.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    Owned(Nd<f64>),
    At(usize),
    Stored(Rc<Stored>, Option<(usize, usize)>),
}

/// The class of channel_readings.py's `FAILURES` that `name` names: those
/// of readings.py's, a result that the channels' bench can't read
/// (ChannelsError) or whose waveforms don't parse (RawFileError).
pub fn failure(name: &str) -> Option<Class> {
    match name {
        "ChannelsError" => Some(Class::ChannelsError),
        "RawFileError" => Some(Class::RawFileError),
        _ => Class::failure(name),
    }
}

/// The channels of `found`, a file's readings, as
/// `ChannelReadings.channels` read them: what the readings record that
/// reading the activity channels failed with, raised of its class; else
/// each period, a later of a state and condition in an earlier one's
/// place, each MOSFET's terminals by name, a later of a name in an earlier
/// one's place, a KeyError of one without its current, "id", as the
/// Python's dict of them raised. A period that shares an earlier reading's
/// values (readings.proto's `Reading.same_as`), as a later logical entry of
/// the pool's group shares its own's, is given a copy of that reading's
/// channels, as it was given its own before they shared; one that names
/// no earlier reading of values is a ValueError (`signoff_readings::holding`).
/// A period that names its plot's rows (`Stored`) holds none of its series,
/// each named in it (`Values::Stored`). A period whose simulation failed
/// (readings.proto's `Reading.failed`) is a RuntimeError in its failure's
/// words (`signoff_readings::failed`), which fails the check's action.
pub fn of_file(found: HotCarriersReadings) -> Result<Dict<At, Channels>, Raised> {
    if !found.failure.is_empty() {
        return Err(match failure(&found.failure_type) {
            Some(class) => Raised::new(class, found.failure),
            None => Raised::new(
                Class::ValueError,
                format!(
                    "the readings record a failure of an unknown class, {}: {}",
                    ledare_literals::quoted(&found.failure_type),
                    found.failure
                ),
            ),
        });
    }
    // Of each reading whose values later ones share, by its position, the
    // last that shares them; and its channels, kept until that one.
    let mut last: HashMap<usize, usize> = HashMap::new();
    for index in 0..found.channels.len() {
        let holder = signoff_readings::holder(&found.channels, index)?;
        if holder != index {
            last.insert(holder, index);
        }
    }
    let mut kept: HashMap<usize, Channels> = HashMap::new();
    let mut channels = Dict::new();
    for (index, reading) in found.channels.into_iter().enumerate() {
        if let Some(Measured::SameAs(position)) = reading.measured {
            let holder = usize::try_from(position).expect("a position that `holder` held");
            let period = if last.get(&holder) == Some(&index) {
                kept.remove(&holder)
            } else {
                kept.get(&holder).cloned()
            };
            channels.insert(
                At {
                    state: reading.state,
                    condition: reading.condition,
                },
                period.expect("the channels of an earlier reading that a later shares"),
            );
            continue;
        }
        let cycled = match reading.measured {
            Some(Measured::Cycled(cycled)) => *cycled,
            Some(Measured::Failed(words)) => {
                return Err(signoff_readings::failed(
                    &At {
                        state: reading.state,
                        condition: reading.condition,
                    },
                    &words,
                ));
            }
            Some(Measured::Stored(stored)) => {
                let period = stored_channels(Rc::new(*stored))?;
                if last.contains_key(&index) {
                    kept.insert(index, period.clone());
                }
                channels.insert(
                    At {
                        state: reading.state,
                        condition: reading.condition,
                    },
                    period,
                );
                continue;
            }
            _ => Default::default(),
        };
        // Each device's terminals by name, a later of a name in an earlier
        // one's place, their values moved out of the message, uncopied.
        let mut values: Dict<String, Dict<String, Series>> = Dict::new();
        for device in cycled.devices {
            let terminals: Dict<String, Series> = device
                .terminals
                .into_iter()
                .map(|t| (t.name, t.values))
                .collect();
            values.insert(device.name, terminals);
        }
        for (_, terminals) in values.iter() {
            if !terminals.contains(&"id".to_string()) {
                return Err(Raised::key("id"));
            }
        }
        let mut amperes = Dict::new();
        let mut volts = Dict::new();
        for (device, terminals) in values.into_iter() {
            let mut rest = Dict::new();
            for (terminal, series) in terminals.into_iter() {
                if terminal == "id" {
                    amperes.insert(device.clone(), Values::Owned(Nd::line(series)));
                } else {
                    rest.insert(terminal, Values::Owned(Nd::line(series)));
                }
            }
            volts.insert(device, rest);
        }
        let period = Channels {
            times: Values::Owned(Nd::line(cycled.times)),
            amperes,
            volts,
        };
        if last.contains_key(&index) {
            kept.insert(index, period.clone());
        }
        channels.insert(
            At {
                state: reading.state,
                condition: reading.condition,
            },
            period,
        );
    }
    Ok(channels)
}

/// The channels of a period that names its plot's rows, `stored`, as
/// `of_file` reads a period held whole: each device's terminals by name, a
/// later of a name in an earlier one's place, a KeyError of one without its
/// current, "id"; each series named in the period (`Values::Stored`).
fn stored_channels(stored: Rc<Stored>) -> Result<Channels, Raised> {
    let mut places: Dict<String, Dict<String, (usize, usize)>> = Dict::new();
    for (d, device) in stored.devices.iter().enumerate() {
        let terminals: Dict<String, (usize, usize)> = device
            .terminals
            .iter()
            .enumerate()
            .map(|(t, terminal)| (terminal.name.clone(), (d, t)))
            .collect();
        places.insert(device.name.clone(), terminals);
    }
    for (_, terminals) in places.iter() {
        if !terminals.contains(&"id".to_string()) {
            return Err(Raised::key("id"));
        }
    }
    let named = |place: (usize, usize)| Values::Stored(stored.clone(), Some(place));
    let mut amperes = Dict::new();
    let mut volts = Dict::new();
    for (device, terminals) in places.into_iter() {
        let mut rest = Dict::new();
        for (terminal, place) in terminals.into_iter() {
            if terminal == "id" {
                amperes.insert(device.clone(), named(place));
            } else {
                rest.insert(terminal, named(place));
            }
        }
        volts.insert(device, rest);
    }
    Ok(Channels {
        times: Values::Stored(stored.clone(), None),
        amperes,
        volts,
    })
}

/// The channels of `found`, as a sweep's readings built in process gave
/// them and hot_carriers_program.py writes them, apart from the readings
/// (channels_part.proto): each period's times, each device's current and
/// each device's terminals' voltages, each array of its shape, so that a
/// device that one gives and the other doesn't, or gives of no terminal,
/// is read as `ChannelReadings.channels` gave it, a later of a name in an
/// earlier one's place, as a dict of them held it; their values moved out,
/// uncopied. A shape whose size isn't its values' is a ValueError, which
/// no file that `channels_file` writes holds.
pub fn of_part(found: ChannelsPart) -> Result<Dict<At, Channels>, Raised> {
    let array = |array: Option<Array>| -> Result<Values, Raised> {
        let Array {
            values,
            shape,
            scalar,
            ..
        } = array.unwrap_or_default();
        let shape = shape
            .into_iter()
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
            .collect::<Vec<usize>>();
        let size = shape
            .iter()
            .try_fold(1usize, |size, &n| size.checked_mul(n));
        if size != Some(values.len()) {
            return Err(Raised::new(
                Class::ValueError,
                format!(
                    "the channels give {} values of the shape {shape:?}",
                    values.len()
                ),
            ));
        }
        // NumPy's scalar, of no dimensions alone.
        let scalar = scalar && shape.is_empty();
        Ok(Values::Owned(Nd {
            values,
            shape,
            scalar,
        }))
    };
    let mut channels = Dict::new();
    for period in found.periods {
        let mut amperes = Dict::new();
        for named in period.amperes {
            amperes.insert(named.name, array(named.values.into_option())?);
        }
        let mut volts = Dict::new();
        for device in period.volts {
            let mut terminals = Dict::new();
            for named in device.terminals {
                terminals.insert(named.name, array(named.values.into_option())?);
            }
            volts.insert(device.name, terminals);
        }
        channels.insert(
            At {
                state: period.state,
                condition: period.condition,
            },
            Channels {
                times: array(period.times.into_option())?,
                amperes,
                volts,
            },
        );
    }
    Ok(channels)
}
