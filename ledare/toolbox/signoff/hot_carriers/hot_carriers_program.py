# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The hot carrier check's program as a sweep and a test measure a block
with it: `measure`, the check's report of what it measures from, which its
Rust program (hot_carriers_report.rs), the program of a block's
`:<block>_<pdk>_hot_carriers_report` action, writes, run as a process on
the files that its action reads (signoff/pool_program.py): its readings,
which hold the electromigration check's pool's readings and the check's
own pool of channels, and the tool's configuration, the PDK's answer of
the check filled from the PDK package's estimates, as the action's
configuration file keeps it (hot_carriers_config.proto,
`hot_carriers_config`). Of readings built in process, each pool's
part is given apart, read where the check reads it, the channels after the
pool's. Its test, `:<block>_<pdk>_hot_carriers`, is
ledare/signoff/reading.py's `hot_carriers`, with hot_carriers_reading.py's
verdict, which the program doesn't contain."""

from __future__ import annotations

from collections.abc import Callable, Iterator, Mapping

import numpy as np
import numpy.typing as npt

from ledare import runfiles as ledare_runfiles
from ledare.pdk import (
    check_estimates,
    estimates_pb2,
    signoff_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.channel_values import Channels
from ledare.signoff.electromigration.at import At
from ledare.signoff.hot_carriers import hot_carriers_config_pb2, hot_carriers_report_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.toolbox.signoff.hot_carriers.channels_part_pb2 import ChannelsPart

# The hazard, its field of `HazardAnswers`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "hot_carriers"

# What reading a pool in process, or making a fill's record, raises that
# the check reports, its report's error: pool_measuring.py's, as the
# check's own refusals are the program's, which neither ever raises.
REPORTED = pool_measuring.ERRORS

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path(
    "ledare/toolbox/signoff/hot_carriers/hot_carriers_report_program"
)

# The type of the report that the program writes, which its callers read it
# as, and a golden test of its fixtures' reports too (fixture_files.py's
# `Program.report`).
REPORT = hot_carriers_report_pb2.HotCarriersReport


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """Ledare's estimates of the hazard's figures on `pdk`, each from its
    library."""
    return check_estimates.load(pdk, ("hot_carriers",), estimates_pb2.PdkEstimate)


def _array(series: npt.ArrayLike) -> ChannelsPart.Array:
    """`series` as float64, as the check's program reads it (nd.rs): its
    values in C order and its shape, and whether it is NumPy's scalar,
    which NumPy indexes in other words."""
    found = np.asarray(series, dtype=np.float64)
    return ChannelsPart.Array(
        values=found.ravel().tolist(),
        shape=found.shape,
        scalar=isinstance(series, np.generic),
    )


def channels_file(found: Mapping[At, Channels]) -> Iterator[bytes]:
    """`found`, the channels read in process, as the program reads them
    apart from the readings (channels_part.proto, hot_carriers/channels.rs's
    `of_part`), a period at a time, each a message of its own, which the
    file holds one after another, as protobuf merges them: its times, each
    device's current, and each device's terminals' voltages, each array of
    its shape, as NumPy held it."""
    for at, period in found.items():
        message = ChannelsPart.Period(
            state=at.state, condition=at.condition, times=_array(period.times)
        )
        for device, values in period.amperes.items():
            message.amperes.add(name=device, values=_array(values))
        for device, terminals in period.volts.items():
            added = message.volts.add(name=device)
            for terminal, values in terminals.items():
                added.terminals.add(name=terminal, values=_array(values))
        yield ChannelsPart(periods=[message]).SerializeToString()


def _channels(
    readings: ChannelReadings,
) -> Callable[[], tuple[Callable[[], Iterator[bytes]] | None, bytes | None]] | None:
    """What reads the channels of `readings` built in process where the
    check reads them, as `ChannelReadings.channels` read them, each time
    anew: what writes them, or the words of what reading them raised that
    the check reports; None of a file's, whose readings hold them."""
    if readings._channels is None:
        return None
    read = readings._channels

    def reading() -> tuple[Callable[[], Iterator[bytes]] | None, bytes | None]:
        try:
            found = dict(read())
        except REPORTED as error:
            return None, pool_program.words_of(error)
        return (lambda: channels_file(found)), None

    return reading


def _of_kind(message: HotCarriersReadings) -> bytes:
    """`message`, the check's readings, of its kind, as the readings action
    writes the check's file and the program holds it to its own
    (`HotCarriersReadings.kind`), whatever kind they state."""
    found = HotCarriersReadings()
    found.CopyFrom(message)
    found.kind = HAZARD
    return found.SerializeToString()


def _recorded(
    own: signoff_pb2.HotCarriers,
    filled: check_estimates.Filled[signoff_pb2.HazardAnswers],
) -> tuple[bytes, dict[int, Exception]]:
    """`filled` as the tool's configuration file keeps it, of the PDK's own
    answer `own`, each fill's record made, and each that couldn't be with
    what making it raised, which the program raises where its check asks
    for that record, as the Python made each only there (pool_program.py's
    `recorded`)."""
    records, unmade = pool_program.recorded(filled.fills)
    found = hot_carriers_config_pb2.HotCarriersConfig(
        own=own, answers=filled.answers.hot_carriers, fills=records
    )
    return found.SerializeToString(), unmade


def measure(given: pool.Given) -> hot_carriers_report_pb2.HotCarriersReport:
    """The check's function of what it measures from: the report of the
    block's MOSFETs at their least lengths, against the PDK's answer filled
    from Ledare's estimates, as the program writes it: as the tool's
    configuration file keeps it (`given.answers`, a `HotCarriersConfig`),
    as its action reads it, read first, as the Python read it, or, where a
    sweep or a test gives none, filled here (`check_estimates.filled`),
    each fill's record made where the check asks for it (`_recorded`)."""
    config = given.answers.read_bytes() if given.answers is not None else None
    filled = None
    own = None
    if config is not None:
        # Its errors first, as the answers' reader raised them.
        hot_carriers_config_pb2.HotCarriersConfig.FromString(config)
    else:
        catalogue = signoff_lib.answers(given.pdk)
        own = catalogue.hot_carriers
        filled = check_estimates.filled(catalogue, estimated(given.pdk))
    readings = given.readings
    if not isinstance(readings, ChannelReadings):
        raise ValueError(
            f"the hot carrier check of {given.target} reads its channels, which "
            "its readings don't give"
        )
    unrecorded: dict[int, Exception] = {}
    if filled is not None:
        assert own is not None
        config, unrecorded = _recorded(own, filled)
    assert config is not None
    return REPORT.FromString(
        pool_program.run(
            PROGRAM,
            given,
            None,
            REPORTED,
            configs=(config,),
            message=lambda: _of_kind(readings.channel_message),
            channels=_channels(readings),
            unrecorded=unrecorded,
        )
    )
