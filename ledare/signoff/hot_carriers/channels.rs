//! The hot carrier check's channels as its readings give them
//! (channel_readings.py's `ChannelReadings.channels`): each activity's
//! period at each condition, its times, and each MOSFET's current through
//! its channel and its terminals' voltages, by its name in the block's flat
//! netlist; or what reading the pool of channels failed with, which the
//! readings record, raised of its class and in its words.

use channel_readings_rust_proto::ledare::HotCarriersReadings;
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use signoff_devices::series::Series;
use signoff_readings::{At, Class, Dict, Raised};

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

/// A series of a period's: held, as a file's readings hold it, or, of
/// channels read in process, the index of its array among the caller's,
/// which the check fetches where it reads it, one device's at a time, so
/// that no copy of them all is held (`HotReadings::fetch`).
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    Owned(Series),
    At(usize),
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
/// reading the pool of channels failed with, raised of its class; else
/// each period, a later of a state and condition in an earlier one's
/// place, each MOSFET's terminals by name, a later of a name in an earlier
/// one's place, a KeyError of one without its current, "id", as the
/// Python's dict of them raised.
pub fn of_file(found: HotCarriersReadings) -> Result<Dict<At, Channels>, Raised> {
    if !found.failure.is_empty() {
        return Err(match failure(&found.failure_type) {
            Some(class) => Raised::new(class, found.failure),
            None => Raised::new(
                Class::ValueError,
                format!(
                    "the readings record a failure of an unknown class, {}: {}",
                    python_format::repr(&found.failure_type),
                    found.failure
                ),
            ),
        });
    }
    let mut channels = Dict::new();
    for reading in found.channels {
        let cycled = match reading.measured {
            Some(Measured::Cycled(cycled)) => *cycled,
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
                    amperes.insert(device.clone(), Values::Owned(series));
                } else {
                    rest.insert(terminal, Values::Owned(series));
                }
            }
            volts.insert(device, rest);
        }
        channels.insert(
            At {
                state: reading.state,
                condition: reading.condition,
            },
            Channels {
                times: Values::Owned(cycled.times),
                amperes,
                volts,
            },
        );
    }
    Ok(channels)
}
