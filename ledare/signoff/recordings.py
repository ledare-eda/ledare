# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The readings of the pool checks' fixtures that their pools simulated,
recorded once (`testdata/<case>_<pdk>.readings.txtpb` of the generator's
package), which the generator reads in their place, so that a fixture's
inputs are the same bytes on every CPU: a simulation's last digits are its
CPU's, and a golden of the fixture's reports held x86's.

Each simulated case's pools are the pool rules' targets, which a block's
are too (fixture_pools.bzl's `signoff_fixture_recordings`), on what the
generator's module's `POOLS` builds of it (pool_inputs.py): their readings
of the package's check are a build's file, `<case>_<pdk>_pool/<check>.binpb`.
record_readings.py writes the recordings of them, its interpreter's and
libraries' versions and its machine at each file's head, and each package's
recordings test holds each recording to them (recordings_held.py), each
given the files as `--simulated=<case>:<pdk>:<path in the runfiles>`
(`Simulated`).
"""

from __future__ import annotations

import platform
from dataclasses import dataclass
from pathlib import Path
from typing import TypeVar

import numpy as np
from google.protobuf import message as message_lib
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.signoff import shared_readings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings

# A recording's message: a pool check's readings, or the hot carriers'.
M = TypeVar("M", bound=message_lib.Message)

# The check whose readings are its own message, with its pool of channels'.
_CHANNELS_READER = "hot_carriers"


@dataclass(frozen=True)
class Simulated:
    """A case's readings as its pools' targets wrote them on a PDK: the
    case, the PDK, and the file's path in the runfiles."""

    case: str
    pdk: str
    path: str

    @staticmethod
    def parse(argument: str) -> Simulated:
        """`<case>:<pdk>:<path>`, as a recorder's and a recordings test's
        `--simulated` gives it. Raises ValueError of another form."""
        case, pdk, path = argument.split(":", 2)
        if not (case and pdk and path):
            raise ValueError(f"{argument!r} isn't <case>:<pdk>:<path>")
        return Simulated(case, pdk, path)

    def readings(self, check: str) -> message_lib.Message:
        """`check`'s readings that the file holds, of its kind (`kind`),
        whole: each reading that shares an earlier one's values given a copy
        of them (shared_readings.py's `resolved`), so that a recording holds,
        and is held to, every logical entry's values, as the decoders give
        them."""
        files = runfiles.Create()
        found = files.Rlocation(self.path) if files is not None else None
        if found is None or not Path(found).exists():
            raise FileNotFoundError(f"{self.path} is not in the runfiles")
        return shared_readings.resolved(
            kind(check).FromString(Path(found).read_bytes())
        )


def kind(check: str) -> type[PoolReadings] | type[HotCarriersReadings]:
    """The message of `check`'s readings: the hot carrier check's own, with
    its pool of channels', or a pool check's."""
    return HotCarriersReadings if check == _CHANNELS_READER else PoolReadings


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
