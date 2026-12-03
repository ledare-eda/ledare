# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the hot carrier check reads of the block's spec and its pools, its
readings (channel_readings.proto's `HotCarriersReadings`): of the
electromigration check's pool, as every check that reads it reads it
(signoff/readings.py), its DC states alone, and of its own pool of
channels, each activity's channels over its period (`channels`). From the
file that the pool's readings action writes (`ChannelReadings.read`), or as
a sweep or a test builds them in process, each pool's part read the first
time that the check reads it. How the channels are written from their
values is here too (`channels_part`), and what reading the pool of channels
may raise that the readings record (`FAILURES`). It holds no bench, which
the check's report then needn't load: the channels' values and their error
are signoff/channel_values.py's, apart from the bench."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from pathlib import Path

import numpy as np

from ledare.signoff import readings
from ledare.signoff.channel_values import Channels, ChannelsError, Series
from ledare.signoff.electromigration.at import At
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings import PoolPart, Readings, cycled
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.shared_readings import holding
from ledare.sim.rawfile import RawFileError

# What loading the pool of channels, binding it to its results or reading
# them may raise that fails the hot carrier check's action where it reads
# the channels, by the name that its readings record it by: what reading
# the electromigration check's pool may raise (signoff/readings.py's
# `FAILURES`), a result that the channels' bench can't read
# (ChannelsError), or whose waveforms don't parse (RawFileError).
FAILURES: Mapping[str, type[Exception]] = {
    **readings.FAILURES,
    "ChannelsError": ChannelsError,
    "RawFileError": RawFileError,
}

# The channels of each activity's period at each condition, read the first
# time that the check reads them, in process. Raises what reading raises.
ChannelsPart = Callable[[], Mapping[At, Channels]]


def channels_part(found: Mapping[At, Channels]) -> list[PoolReadings.Reading]:
    """The channels as the readings record them, in their periods' order,
    each period's MOSFETs sorted by name: of each its channel's current,
    "id", then its terminals' voltages, sorted by name, "d" and "s". The
    channels are read of a protobuf map (channels.proto's `channels`), whose
    order is protobuf's in each process, and the readings must be the same
    bytes of the same channels in every process; the check looks each up by
    name."""
    found_readings = []
    for at, period in found.items():
        values = {
            device: {
                "id": period.amperes[device],
                **{
                    terminal: period.volts[device][terminal]
                    for terminal in sorted(period.volts[device])
                },
            }
            for device in sorted(period.amperes)
        }
        found_readings.append(
            PoolReadings.Reading(
                state=at.state,
                condition=at.condition,
                cycled=cycled(period.times, values),
            )
        )
    return found_readings


def _series(values: Sequence[float]) -> Series:
    """A message's repeated doubles as an array, as signoff/readings.py
    reads a period's."""
    return np.fromiter(values, dtype=np.float64, count=len(values))


def _cycled_values(found: PoolReadings.Cycled) -> dict[str, dict[str, Series]]:
    return {
        device.name: {
            terminal.name: _series(terminal.values) for terminal in device.terminals
        }
        for device in found.devices
    }


def recorded(error: Exception) -> tuple[str, str] | None:
    """`error`'s class, by its name in `FAILURES`, and the words that raise
    it again of that class as they raised it, where it is of one of those
    classes and of words alone; None for anything else, which fails the
    readings action."""
    names = {failure: name for name, failure in FAILURES.items()}
    name = names.get(type(error))
    if name is None or len(error.args) != 1 or not isinstance(error.args[0], str):
        return None
    return name, error.args[0]


class ChannelReadings(Readings):
    """The hot carrier check's readings (`HotCarriersReadings`): `message`,
    as the readings action wrote it, or, given `pool` and `channels`, as a
    sweep or a test reads them in process, each pool's part from them the
    first time that the check reads it."""

    def __init__(
        self,
        message: HotCarriersReadings,
        pool: PoolPart | None = None,
        channels: ChannelsPart | None = None,
    ) -> None:
        super().__init__(message.pool, pool)
        self.channel_message = message
        self._channels = channels

    @staticmethod
    def read(path: Path) -> ChannelReadings:
        """The readings in the file at `path`, as the action wrote them."""
        return ChannelReadings(HotCarriersReadings.FromString(path.read_bytes()))

    def whole(self) -> HotCarriersReadings:
        """The readings whole, each pool's part read where a sweep or a test
        reads it in process, as the action writes them where it reads the
        pools."""
        found = HotCarriersReadings()
        found.CopyFrom(self.channel_message)
        found.pool.CopyFrom(self.complete())
        if self._channels is not None:
            found.channels.extend(channels_part(self._channels()))
        return found

    def channels(self) -> dict[At, Channels]:
        """The channels over each activity's period at each condition, as
        the readings record them (`channels_part`). Raises what reading the
        pool of channels raised, of its class and in its words."""
        if self._channels is not None:
            return dict(self._channels())
        found = self.channel_message
        if found.failure:
            failure = FAILURES.get(found.failure_type)
            if failure is None:
                raise ValueError(
                    "the readings record a failure of an unknown class, "
                    f"{found.failure_type!r}: {found.failure}"
                )
            raise failure(found.failure)
        channels: dict[At, Channels] = {}
        for index, reading in enumerate(found.channels):
            # A period that shares an earlier one's values, as a later
            # logical entry of the pool's group does, is read as that one's.
            held = holding(found.channels, index)
            values = _cycled_values(held.cycled)
            channels[At(reading.state, reading.condition)] = Channels(
                _series(held.cycled.times),
                {device: terminals["id"] for device, terminals in values.items()},
                {
                    device: {t: v for t, v in terminals.items() if t != "id"}
                    for device, terminals in values.items()
                },
            )
        return channels
