# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The recording of the Python's readings (python_baselines.txtpb) and the
comparison that python_baselines_actions_test makes with it: the
recording holds every pool that the BUILD tests, each
with a readings file of every check that the build's listing names of its
PDK and the symmetry check's, once; the comparison names each file that differs,
or that either side lacks, has beyond them or has twice, of copies changed
from the recording, each file read from its path; and the readings
targets' files are named by what they are of, or by their own names.

    python_baselines_unit_test <rlocation of the recording> <block>|<pdk>...
"""

from __future__ import annotations

import hashlib
import os
import sys
import tempfile
import tracemalloc
import unittest
from pathlib import Path

from framework_tests.private import python_baselines, python_baselines_pb2
from ledare.signoff import shared_readings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings

_RECORDING = ""
# The pools that the BUILD tests, each `<block>|<pdk>`.
_POOLS: list[str] = []


def _pool(files: dict[str, bytes]) -> python_baselines_pb2.Pool:
    """A recording of `files`, each by what it is of."""
    pool = python_baselines_pb2.Pool(block="//t:b", pdk="gf180mcuD")
    for name, data in files.items():
        pool.readings.add(
            of=name,
            target=f"//t:b_{name}",
            sha256=hashlib.sha256(data).hexdigest(),
            size=len(data),
        )
    return pool


class RecordingTest(unittest.TestCase):
    def test_it_holds_every_tested_pools_every_file_once(self) -> None:
        baselines = python_baselines.recorded(_RECORDING)
        self.assertEqual(
            sorted(f"{pool.block}|{pool.pdk}" for pool in baselines.pools),
            sorted(_POOLS),
        )
        self.assertEqual(len(_POOLS), 8)
        # Every check's readings on sky130A, and none of the two that
        # gf180mcuD lists unimplemented.
        self.assertEqual(len(python_baselines.required("sky130A")), 10)
        self.assertEqual(
            sorted(
                set(python_baselines.required("sky130A"))
                - set(python_baselines.required("gf180mcuD"))
            ),
            ["high_voltage_wells", "preferred_resistor_currents"],
        )
        for pool in baselines.pools:
            with self.subTest(block=pool.block, pdk=pool.pdk):
                self.assertEqual(
                    sorted(r.of for r in pool.readings),
                    python_baselines.required(pool.pdk),
                )
                for readings in pool.readings:
                    self.assertEqual(len(readings.sha256), 64)
                    self.assertGreater(readings.size, 0)
        self.assertIn("e13e4b00c78fae664681b5d4ac0fb21b3a8e7399", baselines.source)


class DifferencesTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR"))
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.files = {
            name: f"{name}'s readings".encode()
            for name in python_baselines.required("gf180mcuD")
        }
        self.pool = _pool(self.files)

    def found(self, files: dict[str, bytes]) -> list[python_baselines.Found]:
        """`files` written, each in a directory of its own, by what it is
        of, in their order."""
        found: list[python_baselines.Found] = []
        for index, (name, data) in enumerate(files.items()):
            path = self.root / str(len(list(self.root.iterdir()))) / f"{index}.binpb"
            path.parent.mkdir()
            path.write_bytes(data)
            found.append((name, path))
        return found

    def test_the_same_bytes_differ_in_nothing(self) -> None:
        self.assertEqual(
            python_baselines.differences(self.pool, self.found(self.files)), []
        )

    def test_a_file_of_other_bytes_is_named(self) -> None:
        changed = self.found(dict(self.files, voltages=b"other"))
        self.assertEqual(
            python_baselines.differences(self.pool, changed),
            [
                "voltages differs from //t:b_voltages's: 5 bytes of SHA-256 "
                f"{hashlib.sha256(b'other').hexdigest()}, where the Python wrote "
                f"{len(self.files['voltages'])} of "
                f"{hashlib.sha256(self.files['voltages']).hexdigest()}"
            ],
        )

    def test_a_file_recorded_again_is_named_as_the_programs(self) -> None:
        """A file whose recording says that it was recorded again
        (`Readings.rerecorded`) is held to it as any other, and what differs
        is named as what the programs wrote, not the Python."""
        pool = _pool(self.files)
        (voltages,) = [r for r in pool.readings if r.of == "voltages"]
        voltages.rerecorded = "a change that moved it, at a commit"
        self.assertEqual(python_baselines.differences(pool, self.found(self.files)), [])
        changed = self.found(dict(self.files, voltages=b"other"))
        self.assertEqual(
            python_baselines.differences(pool, changed),
            [
                "voltages differs from //t:b_voltages's: 5 bytes of SHA-256 "
                f"{hashlib.sha256(b'other').hexdigest()}, where the programs, "
                f"recorded again, wrote {len(self.files['voltages'])} of "
                f"{hashlib.sha256(self.files['voltages']).hexdigest()}"
            ],
        )

    def test_a_file_of_another_size_alone_is_named(self) -> None:
        pool = _pool(self.files)
        (symmetry,) = [r for r in pool.readings if r.of == "symmetry"]
        symmetry.size += 1
        data = self.files["symmetry"]
        sha256 = hashlib.sha256(data).hexdigest()
        self.assertEqual(
            python_baselines.differences(pool, self.found(self.files)),
            [
                f"symmetry differs from //t:b_symmetry's: {len(data)} bytes of "
                f"SHA-256 {sha256}, where the Python wrote {len(data) + 1} of {sha256}"
            ],
        )

    def test_a_file_that_either_lacks_or_has_beyond_them_is_named(self) -> None:
        found = self.found(self.files)
        unwritten = [(name, path) for name, path in found if name != "hot_carriers"]
        self.assertEqual(
            python_baselines.differences(self.pool, unwritten),
            ["the programs wrote no hot_carriers"],
        )
        extra = self.found(dict(self.files, extra=b"x"))
        self.assertEqual(
            python_baselines.differences(self.pool, extra),
            ["the programs wrote extra, which no pool reads"],
        )
        unrecorded = _pool(
            {k: v for k, v in self.files.items() if k != "electromigration"}
        )
        self.assertEqual(
            python_baselines.differences(unrecorded, found),
            ["the recording lacks electromigration"],
        )
        twice = _pool(self.files)
        twice.readings.add().CopyFrom(twice.readings[0])
        self.assertEqual(
            python_baselines.differences(twice, found),
            [f"the recording has {twice.readings[0].of} twice"],
        )
        beyond = _pool(dict(self.files, extra=b"x"))
        self.assertEqual(
            python_baselines.differences(beyond, found),
            ["the recording has extra, which no pool reads"],
        )
        # The readings of a check that the PDK lists unimplemented, which no
        # tool of its list reads, are beyond its pools'.
        unlisted = self.found(dict(self.files, high_voltage_wells=b"x"))
        self.assertEqual(
            python_baselines.differences(self.pool, unlisted),
            ["the programs wrote high_voltage_wells, which no pool reads"],
        )

    def test_a_file_written_twice_is_named_and_not_compared(self) -> None:
        """Two files of voltages, as two readers might write them, the one
        the recorded bytes: named, and neither held to the recording."""
        found = self.found(self.files)
        (voltages,) = [path for name, path in found if name == "voltages"]
        other = self.found({"voltages": b"other"})
        self.assertEqual(
            python_baselines.differences(self.pool, [*found, *other]),
            ["the programs wrote voltages twice"],
        )
        self.assertEqual(voltages.read_bytes(), self.files["voltages"])

    def test_a_pool_recorded_but_once_is_found(self) -> None:
        baselines = python_baselines_pb2.PythonBaselines(pools=[self.pool])
        self.assertIs(
            python_baselines.pool_of(baselines, "//t:b", "gf180mcuD"),
            baselines.pools[0],
        )
        for pools, count in (([], 0), ([self.pool, self.pool], 2)):
            with self.assertRaises(LookupError) as raised:
                python_baselines.pool_of(
                    python_baselines_pb2.PythonBaselines(pools=pools),
                    "//t:b",
                    "gf180mcuD",
                )
            self.assertEqual(
                str(raised.exception),
                f"{count} recordings of //t:b on gf180mcuD, not one",
            )


class OfActionsTest(unittest.TestCase):
    def test_each_file_is_named_by_what_it_is_of_or_by_its_own_name(self) -> None:
        """A readings target's files, `<block's name>_<pdk>_<of>_readings
        .binpb`, by what they are of; one of another block, another process
        or another kind, by its own name, as a file beyond them."""
        paths = [
            Path("x/ota_gf180mcuD_voltages_readings.binpb"),
            Path("x/ota_gf180mcuD_symmetry_readings.binpb"),
            Path("x/ota_gf180mcuD_hot_carriers_readings.binpb"),
            Path("x/ota_sky130A_voltages_readings.binpb"),
            Path("x/cdac_gf180mcuD_voltages_readings.binpb"),
            Path("x/ota_gf180mcuD_voltages.txt"),
        ]
        self.assertEqual(
            python_baselines.of_actions("//blocks/ota:ota", "gf180mcuD", paths),
            [
                ("voltages", paths[0]),
                ("symmetry", paths[1]),
                ("hot_carriers", paths[2]),
                ("ota_sky130A_voltages_readings.binpb", paths[3]),
                ("cdac_gf180mcuD_voltages_readings.binpb", paths[4]),
                ("ota_gf180mcuD_voltages.txt", paths[5]),
            ],
        )


# A reading's values of 8 MiB, which four later readings share.
_VALUES = 1 << 20
_SHARING = 4


def _shared(first: PoolReadings.Reading, offset: int) -> list[PoolReadings.Reading]:
    """`first`, at the position `offset` of its field, and four later
    readings of its state that share its values."""
    return [first] + [
        PoolReadings.Reading(state=first.state, condition=f"tt, {k}", same_as=offset)
        for k in range(_SHARING)
    ]


def _held(offset: int) -> list[PoolReadings.Reading]:
    """A DC state's values, of one device, at the position `offset` of its
    field, and four later readings that share them (`_shared`)."""
    held = PoolReadings.Reading(state="rest", condition="tt")
    held.held.devices.add(name="M1", terminals=["d"], values=[1.5])
    return _shared(held, offset)


def _period(offset: int) -> list[PoolReadings.Reading]:
    """A period of one device whose terminal d holds 8 MiB of doubles, at
    the position `offset` of its field, and four later readings that share
    it (`_shared`)."""
    period = PoolReadings.Reading(state="cycling", condition="tt")
    period.cycled.times.append(0.0)
    device = period.cycled.devices.add(name="M1")
    device.terminals.add(name="d", values=[float(k) for k in range(_VALUES)])
    return _shared(period, offset)


class WholeTest(unittest.TestCase):
    """A readings file whose readings share values is hashed whole, as the
    decoders give it, and streamed: what the comparison holds is no more
    than a record's slices of the mapped file, whatever the readings that
    share it, of a pool check's file and of the hot carrier check's, whose
    pool's part is counted before it is hashed."""

    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR"))
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_shared_readings_are_hashed_whole_in_a_records_memory(self) -> None:
        for of, message in (
            ("voltages", PoolReadings(read=True)),
            ("hot_carriers", HotCarriersReadings(pool=PoolReadings(read=True))),
        ):
            with self.subTest(of=of):
                if isinstance(message, HotCarriersReadings):
                    message.pool.currents.extend(_held(0))
                    message.channels.extend(_period(0))
                else:
                    # The period after the DC state's, as the voltages hold
                    # them, its position past them.
                    message.voltages.extend(_held(0) + _period(1 + _SHARING))
                path = self.root / f"{of}.binpb"
                path.write_bytes(message.SerializeToString(deterministic=True))
                whole = shared_readings.resolved(message).SerializeToString(
                    deterministic=True
                )
                expected = (hashlib.sha256(whole).hexdigest(), len(whole))
                # Of 8 MiB, shared four times: 40 MiB whole.
                self.assertGreater(len(whole), (_SHARING + 1) * 8 * _VALUES - 1)
                del message, whole
                tracemalloc.start()
                try:
                    found = python_baselines._whole(of, path)
                    _, peak = tracemalloc.get_traced_memory()
                finally:
                    tracemalloc.stop()
                self.assertEqual(found, expected)
                print(f"{of}: peak {peak} bytes", file=sys.stderr)
                self.assertLess(peak, 1 << 20)

    def test_readings_that_share_nothing_are_their_own_bytes(self) -> None:
        message = PoolReadings(read=True)
        message.voltages.add(state="rest", condition="tt").held.devices.add(
            name="M1", terminals=["d"], values=[1.5]
        )
        path = self.root / "plain.binpb"
        data = message.SerializeToString(deterministic=True)
        path.write_bytes(data)
        self.assertEqual(
            python_baselines._whole("voltages", path),
            (hashlib.sha256(data).hexdigest(), len(data)),
        )


if __name__ == "__main__":
    _RECORDING = sys.argv[1]
    _POOLS = sys.argv[2:]
    del sys.argv[1:]
    unittest.main()
