# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The hot carrier check's channels as values, and the error of a channel
result that its readings can't read (`ChannelsError`), which the check's
Python reads in its readings (hot_carriers/channel_readings.py) and raises
where they record it; the readings' program reads the channels in Rust
(ledare/signoff/measure/extract.rs)."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt

# A device's current or a terminal's voltage at each time of a period.
Series = npt.NDArray[np.float64]


class ChannelsError(ValueError):
    """A deck or a result that the channels' bench can't read."""


@dataclass(frozen=True)
class Channels:
    """A period of an activity: at each of `times`, in seconds, which run
    from the period's start to its end, each MOSFET's current through its
    channel, positive from its drain to its source (`amperes`), and its
    terminals' voltages (`volts`), by its name in the block's flat
    netlist."""

    times: Series
    amperes: Mapping[str, Series]
    volts: Mapping[str, Mapping[str, Series]]
