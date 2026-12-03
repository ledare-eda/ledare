# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The readings of a pool's logical entries that share an earlier reading's
values (readings.proto's `Reading.same_as`), as the later logical entries of
a pool's group share their stored entry's own (ledare/signoff/measure/
layout_pool.rs's `Pooled`), read as signoff/readings.rs reads them: each
given the values of the reading whose position it names (`holding`), as the
Python that reads a file's readings reads them (readings.py,
hot_carriers/channel_readings.py); and the readings whole, each such reading
given a copy of those values (`resolved`), as the readings action wrote them
before a pool's groups shared their values, which the fixtures' recordings,
the compressed fixture goldens and the framework tests' baselines hold, so
that today's expected values test the readings as the decoders give
them.

A period that names its plot's rows (readings.proto's `Stored`), as the
readings action writes an activity's period, holds none of its values: the
Python that reads a file's readings is given them held whole, as the
readings action wrote them before periods named their rows, by the program
//ledare/signoff:resolved_readings (fixture_pools.bzl's fixture readings,
ledare.bzl's baseline readings), and `holding` refuses one that it is given
unresolved."""

from __future__ import annotations

from collections.abc import Sequence
from typing import TypeVar

from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings

# A check's readings: a pool check's, or the hot carrier check's.
M = TypeVar("M", bound=PoolReadings | HotCarriersReadings)


def holding(
    readings: Sequence[PoolReadings.Reading], index: int
) -> PoolReadings.Reading:
    """The reading whose values `readings`' `index`th holds, of a repeated
    field of a file's readings, as signoff/readings.rs's `holding` reads it:
    itself, where it holds its own, or, where it shares an earlier reading's,
    the reading at the position that it names, which holds its own. Raises
    ValueError where it names no earlier reading, or one that names another
    in turn, which no readings action writes; and where the reading whose
    values it gives names its plot's rows rather than holds them (`Stored`),
    which the Python reads held whole (resolved_readings)."""
    reading = readings[index]
    if reading.WhichOneof("measured") != "same_as":
        return _held_whole(reading, index)
    position = reading.same_as
    if position < index and readings[position].WhichOneof("measured") != "same_as":
        return _held_whole(readings[position], index)
    raise ValueError(
        f"reading {index} of the readings is the same as reading {position}, "
        "which isn't an earlier reading of values"
    )


def _held_whole(reading: PoolReadings.Reading, index: int) -> PoolReadings.Reading:
    """`reading`, which gives the `index`th reading its values, where it
    holds them; a ValueError where it names its plot's rows."""
    if reading.WhichOneof("measured") == "stored":
        raise ValueError(
            f"reading {index} of the readings names its plot's rows, which the "
            "Python reads held whole, as //ledare/signoff:resolved_readings "
            "writes them"
        )
    return reading


def _resolve(readings: Sequence[PoolReadings.Reading]) -> list[PoolReadings.Reading]:
    """`readings`, each that shares an earlier reading's values given a copy
    of them in their place, its own state and condition kept."""
    found = []
    for index, reading in enumerate(readings):
        whole = PoolReadings.Reading()
        whole.CopyFrom(holding(readings, index))
        whole.state, whole.condition = reading.state, reading.condition
        found.append(whole)
    return found


def _resolved_pool(message: PoolReadings) -> None:
    """Resolves `message`'s currents and voltages in place."""
    currents, voltages = _resolve(message.currents), _resolve(message.voltages)
    message.ClearField("currents")
    message.currents.extend(currents)
    message.ClearField("voltages")
    message.voltages.extend(voltages)


def resolved(message: M) -> M:
    """A copy of `message`, a check's readings, each reading that shares an
    earlier one's values given a copy of them: of a pool check's, its
    currents and its voltages; of the hot carrier check's, those of its
    pool's part and its channels."""
    found = type(message)()
    found.CopyFrom(message)
    if isinstance(found, HotCarriersReadings):
        if found.HasField("pool"):
            _resolved_pool(found.pool)
        channels = _resolve(found.channels)
        found.ClearField("channels")
        found.channels.extend(channels)
    else:
        _resolved_pool(found)
    return found
