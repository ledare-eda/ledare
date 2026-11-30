# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The readings that the pool checks' fixtures' generators simulated in
their process, recorded once (`testdata/<case>_<pdk>.readings.txtpb` of the
generator's package), which the generator reads in their place, so that a
fixture's inputs are the same bytes on every CPU: a simulation's last
digits are its CPU's, and a golden of the fixture's reports held x86's.

record_readings.py writes them, simulating each case as the generator did,
its interpreter's and libraries' versions and its machine at each file's
head. Each package's recordings test simulates them again and holds each
recording to it (recordings_held.py). A generator's module gives its cases'
simulations (`SIMULATED`, `Simulated`), each by its case's name, of each
PDK that its fixture is written on, each its readings of a spec's pool
simulated in process by the Rust programs that a pool's actions run
(`simulated`).
"""

from __future__ import annotations

import platform
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, TypeVar

import numpy as np
from google.protobuf import message as message_lib
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import local_pool
from ledare.spec.spec import Spec

# A recording's message: a pool check's readings, or the hot carriers'.
M = TypeVar("M", bound=message_lib.Message)


@dataclass(frozen=True)
class Simulated:
    """A case's readings simulated in process, of a PDK's name, a pool
    check's or the hot carriers' (`HotCarriersReadings`), and the PDKs that
    its fixture is written on."""

    readings: Callable[[str], message_lib.Message]
    pdks: Sequence[str]


def simulated(
    spec: Callable[[pdk_lib.Pdk], Spec[Any, Any]],
    target: str,
    check: str,
    kind: type[M],
    max_conditions: int | None = None,
) -> Callable[[str], M]:
    """`check`'s readings, a message of `kind`, of the block of `spec`'s on
    a PDK, by its name, which `target` names, its pool simulated in process
    by the Rust programs that a pool's actions run, at the first
    `max_conditions` of its use's conditions, or all, by the PDK's answers
    of the pool's programs (local_pool.py's `readings_of`): a case's
    simulation."""

    def readings(pdk: str) -> M:
        found = local_pool.readings_of(
            spec(pdk_lib.load(pdk)), target, [check], max_conditions=max_conditions
        )
        return kind.FromString(found[check])

    return readings


def name(case: str, pdk: str) -> str:
    """The file of `case`'s recording on `pdk`, in its package's testdata."""
    return f"{case}_{pdk}.readings.txtpb"


def read(package: str, case: str, pdk: str, kind: type[M]) -> M:
    """`case`'s readings on `pdk` as `package`'s testdata records them, a
    message of `kind`, which must be in the runfiles."""
    files = runfiles.Create()
    location = ledare_runfiles.own_path(f"{package}/testdata/{name(case, pdk)}")
    found = files.Rlocation(location) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(
            f"{location} is not in the runfiles: record it with "
            "//ledare/signoff:record_readings"
        )
    return text_format.Parse(Path(found).read_text(), kind())


def written(readings: message_lib.Message) -> str:
    """`readings` as their recording's text: its head, the proto's file and
    message first, as every textproto's (//tools/lint:textproto_headers),
    then the message, each double the shortest that reads back to it, as
    the recorder writes it before the repository's formatter lays it out
    (record_readings.py)."""
    import scipy

    descriptor = readings.DESCRIPTOR
    assert descriptor is not None
    head = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "# The readings of a fixture that its generator simulated in its\n"
        "# process, recorded by //ledare/signoff:record_readings: don't edit\n"
        "# it, record it again (ledare/signoff/recordings.py).\n"
        f"# Python {platform.python_version()}, NumPy {np.__version__}, "
        f"SciPy {scipy.__version__}, on {platform.machine()}.\n"
    )
    return head + text_format.MessageToString(readings)
