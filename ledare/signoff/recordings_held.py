# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the recordings of the readings of the pool checks' fixtures
(recordings.py) to the readings that their pools' targets write, as parsed
messages, whatever the file's layout: on x86, where they were recorded,
exactly, each double by its bits, the two messages' serialized bytes alike;
elsewhere, every field alike but each finite double, held within `RTOL` of
its repeated field's largest finite figure, as a simulation's last digits
are its CPU's, and one that isn't finite exactly. Each package's recordings
test runs it, of its package and its check (`--package`, `--check`) and of
each case's readings (`--simulated`, recordings.py's `Simulated`), printing
each recording's largest difference, what another CPU's figures move by.
"""

from __future__ import annotations

import argparse
import math
import platform
import sys
import unittest

from google.protobuf import descriptor as descriptor_lib
from google.protobuf import message as message_lib

from ledare.signoff import recordings

# How far a figure recorded on x86 may be from the same simulation's on
# another CPU, of the largest figure of its repeated field, or its own
# where it stands alone: 1e-10, of Apple silicon's largest difference,
# 4.40e-12, the inverter's `diode_both` pool's currents
# (fixture_pools_test.py), once each transient took `option trtol=1`
# (ledare/toolbox/ngspice/docs/decisions.md, "A transient holds each step's
# local truncation error to its tolerance itself ..."), whose step control
# reads the solution and so carries a CPU's last digits into the activity's
# time points. Its others then: the hot carriers' `simulated` 3.29e-12
# (and their `diode_both` readings'), the `diode_both` voltages' and diode
# bias's 2.23e-12, the diode bias's `simulated_cycling` 2.07e-13 and the
# voltages' `activity_simulated` 1.45e-13. Before it, 1e-12, of 3.85e-14,
# the resistor currents' `simulated`, at c6e3f671b and 23e4042ca.
RTOL = 1e-10


def on_x86() -> bool:
    """Whether this machine is x86, where the recordings were made."""
    return platform.machine().lower() in ("x86_64", "amd64")


def differences(recorded: message_lib.Message, fresh: message_lib.Message) -> list[str]:
    """Where `fresh`, a case's readings simulated again, differs from
    `recorded`, its recording: of every field, its value, but of a double,
    within `RTOL` of its repeated field's largest figure; each a line that
    names the field's path. None on x86 unless their serialized bytes
    differ."""
    if on_x86():
        if recorded.SerializeToString(deterministic=True) == fresh.SerializeToString(
            deterministic=True
        ):
            return []
        found = _differences(recorded, fresh, "", 0.0)
        return found or ["the bytes differ, though every field is alike"]
    return _differences(recorded, fresh, "", RTOL)


def largest(recorded: message_lib.Message, fresh: message_lib.Message) -> float:
    """The largest difference of a double between `recorded` and `fresh`,
    of its repeated field's largest figure, where every other field is
    alike: what a machine's figures move by against x86's."""
    found = [0.0]
    _differences(recorded, fresh, "", float("inf"), found)
    return found[0]


def _differences(
    recorded: message_lib.Message,
    fresh: message_lib.Message,
    path: str,
    rtol: float,
    most: list[float] | None = None,
) -> list[str]:
    found: list[str] = []
    descriptor = recorded.DESCRIPTOR
    assert descriptor is not None
    for field in descriptor.fields:
        at = f"{path}.{field.name}" if path else field.name
        mine, theirs = getattr(recorded, field.name), getattr(fresh, field.name)
        repeated = field.is_repeated
        if field.type == descriptor_lib.FieldDescriptor.TYPE_MESSAGE:
            if repeated and field.message_type.GetOptions().map_entry:
                mine, theirs = dict(mine), dict(theirs)
                if sorted(mine) != sorted(theirs):
                    found.append(f"{at}: keys {sorted(mine)} against {sorted(theirs)}")
                    continue
                pairs = [(f"{at}[{k!r}]", mine[k], theirs[k]) for k in sorted(mine)]
            elif repeated:
                if len(mine) != len(theirs):
                    found.append(f"{at}: {len(mine)} against {len(theirs)}")
                    continue
                pairs = [
                    (f"{at}[{k}]", m, t) for k, (m, t) in enumerate(zip(mine, theirs))
                ]
            else:
                if recorded.HasField(field.name) != fresh.HasField(field.name):
                    found.append(f"{at}: set against unset")
                    continue
                pairs = [(at, mine, theirs)]
            for where, m, t in pairs:
                if isinstance(m, message_lib.Message):
                    found.extend(_differences(m, t, where, rtol, most))
                elif m != t:
                    found.append(f"{where}: {m!r} against {t!r}")
            continue
        if field.type in (
            descriptor_lib.FieldDescriptor.TYPE_DOUBLE,
            descriptor_lib.FieldDescriptor.TYPE_FLOAT,
        ):
            values = list(mine) if repeated else [mine]
            others = list(theirs) if repeated else [theirs]
            if len(values) != len(others):
                found.append(f"{at}: {len(values)} figures against {len(others)}")
                continue
            # The scale of the recording's finite figures alone, so that an
            # infinity can't make every difference beside it nothing; a
            # figure that isn't finite is held exactly, a NaN to a NaN.
            scale = max((abs(v) for v in values if math.isfinite(v)), default=0.0)
            for k, (v, o) in enumerate(zip(values, others)):
                if not (math.isfinite(v) and math.isfinite(o)):
                    if v != o and not (math.isnan(v) and math.isnan(o)):
                        found.append(f"{at}[{k}]: {v!r} against {o!r}")
                    continue
                off = abs(v - o)
                if most is not None and scale > 0:
                    most[0] = max(most[0], off / scale)
                if not off <= rtol * scale and v != o:
                    found.append(f"{at}[{k}]: {v!r} against {o!r}")
            continue
        if mine != theirs:
            found.append(f"{at}: {mine!r} against {theirs!r}")
    return found


_PACKAGE = ""
_CHECK = ""
_SIMULATED: list[recordings.Simulated] = []


class RecordingsTest(unittest.TestCase):
    """Each recording of the package's fixtures against its pools' readings."""

    def test_each_recording_is_its_simulation(self) -> None:
        self.assertTrue(_SIMULATED, "no --simulated case")
        for simulated in _SIMULATED:
            case, pdk = simulated.case, simulated.pdk
            with self.subTest(case=case, pdk=pdk):
                fresh = simulated.readings(_CHECK)
                recorded = recordings.read(_PACKAGE, case, pdk, type(fresh))
                print(
                    f"{case} on {pdk}, on {platform.machine()}: "
                    f"{largest(recorded, fresh):.3g} of a field's largest figure",
                    file=sys.stderr,
                )
                self.assertEqual(differences(recorded, fresh), [])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--package", required=True)
    parser.add_argument("--check", required=True)
    parser.add_argument(
        "--simulated", action="append", default=[], type=recordings.Simulated.parse
    )
    known, rest = parser.parse_known_args()
    _PACKAGE, _CHECK, _SIMULATED = known.package, known.check, known.simulated
    unittest.main(argv=[sys.argv[0], *rest])
