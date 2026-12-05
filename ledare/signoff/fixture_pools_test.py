# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sign-off's pools of the checks' test fixtures, by the pool rules that a
block's are (fixture_pools.bzl), each held to what the Python wrote of the
same block, one that places no child, before step 8 of
proposals/done/measurement_api.md deleted it, recorded
(ledare/signoff/record_python.py): each check's readings of the inverter's
pool and of its channels (`diode_both_gf180mcuD_pool`), to those that the
Python read in process (`pool_readings.in_process`), whole and by their
digests, or, of the checks that hold its activity, to the Rust programs'
own, recorded again as the metered transient's solver moved them
(`_DIODE_BOTH`); the symmetry check's of a mirror whose extracted netlist is
written out (`mirror_gf180mcuD_calibration`,
`mirror_unbiased_gf180mcuD_calibration`), to the readings that the
Python's calibration and readings' program wrote (`calibration.catalog`,
`preparation.local`, read.py); and of a use that the PDK's limits don't
cover (`logic_200_gf180mcuD_pool`), each check's readings, to the
Python's of an empty pool, which are what the spec declares and its use
(`pool_readings.base`). They were local_pool_test.py's, of the pools run in
process, until the lead's decision 10 of proposals/done/bazel_sweeps.md moved
them onto the pool rules."""

from __future__ import annotations

import gzip
import hashlib
import unittest
from collections import Counter
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import (
    fixture_pools,
    pool_readings,
    recordings,
    recordings_held,
    shared_readings,
)
from ledare.signoff.electromigration.inverter_pools import POOLS
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings

TARGET = "//t:inverter"
GF180 = pdk_testing.load("gf180mcuD")

# The package of the pools' targets.
_PACKAGE = "ledare/signoff"

# Each check's readings of the inverter under the spec diode_both, at the
# 25 conditions of its use at 125 °C: each file's SHA-256 and size, as six
# of them are 755 kB. The checks that read the same parts of the pool and
# the spec have the same bytes. Those of narrow_poly and poly_currents,
# which hold the DC state alone, are as the Python read them in process
# (`pool_readings.in_process`), recorded at main 42ba7b2ea on x86_64 before
# step 8 of proposals/done/measurement_api.md deleted it. The other seven
# hold the activity's period too, which the metered transient's solver
# moved (SPARSE; decisions/netlists_and_simulation.md, "An activity's
# metered transient solves on SPARSE ..."), so they are recorded again, on
# x86_64, of the Rust programs' readings at commit 433c9912f of pull
# request #111 (the same file's "Historical simulation byte hashes ..."):
# each DC state's reading still the Python's bytes, and each period's
# figures within 1.9e-15 of their series' largest of the Python's in the
# voltages (diode_bias, high_voltage_wells, voltages), 1.82e-13 in the
# currents (electromigration, preferred_resistor_currents,
# resistor_currents) and 5.18e-15 in the hot carrier check's channels, the
# times the same.
_DIODE_BOTH = {
    "diode_bias": (
        "56a1be00a7329da0773c8cb9d2441b475499bd3ee7771d36cfc8f19d892a8840",
        754687,
    ),
    "electromigration": (
        "c1c441370ae625f7cf10b9b4cb2f70e5bfbce7e8c251f3d27ef79c40f93cece2",
        754469,
    ),
    "high_voltage_wells": (
        "56a1be00a7329da0773c8cb9d2441b475499bd3ee7771d36cfc8f19d892a8840",
        754687,
    ),
    "hot_carriers": (
        "0d7cfbb67c41660c70fe94675f4a8b2ab01f195800312a318e87ed212c0b0d5e",
        592475,
    ),
    "narrow_poly": (
        "e5d570834dfceea2e694ef261f422f7812c1b0d7755d55acdf60a15b5e4e8814",
        5759,
    ),
    "poly_currents": (
        "e5d570834dfceea2e694ef261f422f7812c1b0d7755d55acdf60a15b5e4e8814",
        5759,
    ),
    "preferred_resistor_currents": (
        "599245852fbba5c3f225cb7bc5a941cc925c501291845a8b9359e1aa408a7013",
        754687,
    ),
    "resistor_currents": (
        "599245852fbba5c3f225cb7bc5a941cc925c501291845a8b9359e1aa408a7013",
        754687,
    ),
    "voltages": (
        "56a1be00a7329da0773c8cb9d2441b475499bd3ee7771d36cfc8f19d892a8840",
        754687,
    ),
}


def _testdata(name: str) -> Path:
    """The file `name` of the package's testdata, in the runfiles."""
    location = own_path(f"ledare/signoff/testdata/{name}")
    files = runfiles.Create()
    found = files.Rlocation(location) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{location} is not in the runfiles")
    return Path(found)


def _diode_both_recorded(check: str) -> PoolReadings | HotCarriersReadings:
    """`check`'s readings of the inverter under the spec diode_both as the
    Python read them, or as recorded again (`_DIODE_BOTH`), recorded whole,
    compressed."""
    kind = (
        HotCarriersReadings if pool_readings.READERS[check].channels else PoolReadings
    )
    path = _testdata(f"local_pool_diode_both_{check}_gf180mcuD.readings.binpb.gz")
    return kind.FromString(gzip.decompress(path.read_bytes()))


def _symmetry_recorded(name: str) -> SymmetryReadings:
    """The symmetry readings of the mirror under the spec `name` as the
    Python wrote them, recorded."""
    path = _testdata(f"local_pool_{name}_gf180mcuD.readings.txtpb")
    return text_format.Parse(path.read_text(), SymmetryReadings())


class ReadingsTest(unittest.TestCase):
    def test_each_checks_readings_are_the_pythons(self) -> None:
        """Every check's readings of the inverter's DC state and activity at
        each condition of its use, and the hot carrier check's of its
        channels too, written by the Rust programs, are the bytes that the
        Python read of the same spec in process, its own pool's, or those
        recorded again of the checks that hold the activity, as their
        digests and sizes pin them (`_DIODE_BOTH`), on x86, where they were
        recorded; their recording whole, each figure within a simulation's
        last digits of its CPU's elsewhere (recordings_held.py); and what
        each holds of the use and the pool."""
        written = fixture_pools.every_reading(_PACKAGE, "diode_both_gf180mcuD_pool")
        checks = sorted(pool_readings.READERS)
        self.assertEqual(sorted(written), checks)
        self.assertEqual(sorted(_DIODE_BOTH), checks)
        # Whole: the readings that share an earlier one's values, as the
        # conditions that differ only in their passive corner do, given
        # them, as the decoders give them and the Python wrote them.
        found = {
            check: shared_readings.resolved(
                recordings.kind(check).FromString(data)
            ).SerializeToString(deterministic=True)
            for check, data in written.items()
        }
        if recordings_held.on_x86():
            self.assertEqual(
                {
                    check: (hashlib.sha256(data).hexdigest(), len(data))
                    for check, data in found.items()
                },
                _DIODE_BOTH,
            )
        for check in checks:
            with self.subTest(check=check):
                recorded = _diode_both_recorded(check)
                data = recorded.SerializeToString(deterministic=True)
                self.assertEqual(
                    (hashlib.sha256(data).hexdigest(), len(data)), _DIODE_BOTH[check]
                )
                self.assertEqual(
                    recordings_held.differences(
                        recorded, type(recorded).FromString(found[check])
                    ),
                    [],
                )
        # Of each part that the checks read: the DC state and the activity
        # at each of the 25 conditions, the activity's over its period.
        message = PoolReadings.FromString(written["voltages"])
        self.assertTrue(message.read)
        self.assertEqual([s.name for s in message.declared.states], ["midway"])
        self.assertEqual([a.name for a in message.declared.activities], ["cycling"])
        self.assertEqual(len(message.use.conditions), 25)
        self.assertEqual(
            Counter(reading.state for reading in message.voltages),
            Counter({"midway": 25, "cycling": 25}),
        )
        hot = HotCarriersReadings.FromString(written["hot_carriers"])
        self.assertEqual(
            Counter(reading.state for reading in hot.channels), Counter({"cycling": 25})
        )

    def test_a_use_that_the_limits_dont_cover_plans_nothing(self) -> None:
        """At 200 °C, which no column of the PDK's limits covers, the pool
        plans nothing, and each check's readings are the Python's of an
        empty pool, which its action wrote of what the spec declares and of
        its use alone (`pool_readings.base`), the hot carrier check's in its
        own readings, without the pool's part; their kind left out, as the
        pools' targets resolve them (resolved_readings.rs)."""
        spec = POOLS["logic_200"].spec(GF180)
        found = fixture_pools.every_reading(_PACKAGE, "logic_200_gf180mcuD_pool")
        checks = sorted(pool_readings.READERS)
        self.assertEqual(sorted(found), checks)
        for check in checks:
            with self.subTest(check=check):
                expected = pool_readings.base(spec, TARGET, GF180.name, check)
                expected.ClearField("kind")
                whole = (
                    HotCarriersReadings(pool=expected)
                    if pool_readings.READERS[check].channels
                    else expected
                )
                self.assertEqual(
                    found[check], whole.SerializeToString(deterministic=True)
                )
        message = PoolReadings.FromString(found["electromigration"])
        self.assertFalse(message.read)
        self.assertTrue(message.HasField("use"))
        self.assertEqual(message.use.temperature_c, 200)


class SymmetryTest(unittest.TestCase):
    def test_the_readings_are_the_pythons(self) -> None:
        """Of the mirror's spec, its DC state measured, its devices held and
        its unit's Monte Carlo samples reduced; and of its spec that
        declares no DC state, nothing measured: each the readings that the
        Python wrote, as recorded, on x86 the same bytes, elsewhere each
        figure within a simulation's last digits of its CPU's
        (recordings_held.py)."""
        found = {
            name: SymmetryReadings.FromString(
                fixture_pools.symmetry(_PACKAGE, f"{name}_gf180mcuD_calibration")
            )
            for name in ("mirror", "mirror_unbiased")
        }
        for name, rust in found.items():
            with self.subTest(spec=name):
                self.assertEqual(
                    recordings_held.differences(_symmetry_recorded(name), rust), []
                )
        # The biased mirror's calibration measured its DC state and its
        # unit's spread at each finger's current; the unbiased's, nothing.
        biased = found["mirror"]
        self.assertEqual(
            (biased.typical_state, biased.calibrated, biased.has_operating_point),
            ("fed", True, True),
        )
        self.assertEqual(len(biased.sigmas), 1)
        self.assertGreater(biased.sigmas[0].sigma, 0)
        unbiased = found["mirror_unbiased"]
        self.assertEqual(
            (
                unbiased.no_operating_point,
                unbiased.has_operating_point,
                len(unbiased.sigmas),
            ),
            ("a fixture of a spec that declares no DC state", False, 0),
        )


if __name__ == "__main__":
    unittest.main()
