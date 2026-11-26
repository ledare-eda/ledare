"""The hot carrier check's program as a sweep and a test measure a block
with it: `measure`, the check's report of what it measures from, which its
Rust program (hot_carriers_report.rs), the program of a block's
`:<block>_<pdk>_hot_carriers_report` action, writes, run as a process on
the files that its action reads (signoff/pool_program.py): its readings,
which hold the electromigration check's pool's readings and the check's
own pool of channels, and the PDK's answers of the check filled from
Ledare's estimates, as the action's answers file keeps them
(ledare/pdk/signoff_answers.py). Of readings built in process, each pool's
part is given apart, read where the check reads it, the channels after the
pool's. Its test, `:<block>_<pdk>_hot_carriers`, is
ledare/signoff/reading.py's `hot_carriers`, with hot_carriers_reading.py's
verdict, which the program doesn't contain."""

from __future__ import annotations

from collections.abc import Callable, Iterator, Mapping

import numpy as np
import numpy.typing as npt

from ledare.pdk import (
    check_estimates,
    estimated_figure_pb2,
    estimates_pb2,
    signoff_answers_pb2,
    signoff_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.hot_carriers_estimates_listing import ESTIMATES
from ledare.signoff import pool, pool_measuring, pool_program
from ledare.signoff.channel_values import Channels
from ledare.signoff.electromigration.at import At
from ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channels_part_pb2 import ChannelsPart
from ledare.signoff.hot_carriers.hot_carriers import HotCarriersError

# The hazard, its field of `Signoff`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "hot_carriers"

# What reading a pool in process raises that the check's Python reported,
# its report's error (hot_carriers.py's `measure_target`).
REPORTED = (*pool_measuring.ERRORS, HotCarriersError)

# The program, in the runfiles, as its action builds it.
PROGRAM = "_main/ledare/signoff/hot_carriers/hot_carriers_report_program"


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """Ledare's estimates of the hazard's figures on `pdk`, each from its
    library."""
    return check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)


def _array(series: npt.ArrayLike) -> ChannelsPart.Array:
    """`series` as float64, as the check's binding reads it
    (hot_carriers.py's `_array`): its values in C order and its shape, and
    whether it is NumPy's scalar, which NumPy indexes in other words."""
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
    its shape, as the binding read it."""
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
) -> Callable[[], tuple[Callable[[], Iterator[bytes]] | None, str | None]] | None:
    """What reads the channels of `readings` built in process where the
    check reads them, as `ChannelReadings.channels` read them, each time
    anew: what writes them, or the words of what reading them raised that
    the check reports; None of a file's, whose readings hold them."""
    if readings._channels is None:
        return None
    read = readings._channels

    def reading() -> tuple[Callable[[], Iterator[bytes]] | None, str | None]:
        try:
            found = dict(read())
        except REPORTED as error:
            return None, str(error)
        return (lambda: channels_file(found)), None

    return reading


def _recorded(
    filled: check_estimates.Filled[signoff_pb2.Signoff],
) -> tuple[bytes, tuple[int, Exception] | None]:
    """`filled` as its answers file keeps it, of the hazard's fills, in
    order, each record made before the first that couldn't be, and that
    fill and what making its record raised; that fill's record, and each
    later one's, unmade, as the Python made each only where its check
    asked for it (check_estimates.py's `Fill.words`), which the program
    asks for there (pool_program.py's `run`). Another hazard's fill holds
    its hazard alone, which the check reads of it."""
    records: list[estimated_figure_pb2.EstimatedFigure] = []
    unrecorded: tuple[int, Exception] | None = None
    for k, fill in enumerate(filled.fills):
        if fill.hazard == HAZARD and unrecorded is None:
            try:
                records.append(fill.record)
                continue
            except Exception as error:
                unrecorded = (k, error)
        records.append(estimated_figure_pb2.EstimatedFigure(hazard=fill.hazard))
    found = signoff_answers_pb2.SignoffAnswers(answers=filled.answers, fills=records)
    return found.SerializeToString(), unrecorded


def measure(given: pool.Given) -> hot_carriers_report_pb2.HotCarriersReport:
    """The check's function of what it measures from: the report of the
    block's MOSFETs at their least lengths, against the PDK's answer filled
    from Ledare's estimates, as the program writes it: as the PDK's answers
    file of the check keeps the catalogue (`given.answers`), as its action
    reads it, read first, as the Python read it, or, where a sweep or a
    test gives none, filled here (`check_estimates.filled`), each fill's
    record made where the check asks for it (`_recorded`)."""
    answers = given.answers.read_bytes() if given.answers is not None else None
    filled = None
    if answers is not None:
        # Its errors first, as signoff_answers.py's `read` raised them.
        signoff_answers_pb2.SignoffAnswers.FromString(answers)
    else:
        filled = check_estimates.filled(
            signoff_lib.load(given.pdk), estimated(given.pdk)
        )
    readings = given.readings
    if not isinstance(readings, ChannelReadings):
        raise ValueError(
            f"the hot carrier check of {given.target} reads its channels, which "
            "its readings don't give"
        )
    unrecorded = None
    if filled is not None:
        answers, unrecorded = _recorded(filled)
    return hot_carriers_report_pb2.HotCarriersReport.FromString(
        pool_program.run(
            PROGRAM,
            given,
            None,
            REPORTED,
            answers=answers,
            message=readings.channel_message.SerializeToString,
            channels=_channels(readings),
            unrecorded=unrecorded,
        )
    )
