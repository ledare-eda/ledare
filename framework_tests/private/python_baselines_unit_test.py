# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The recording of the Python's readings (python_baselines.txtpb) and the
comparison that python_baselines_test and python_baselines_actions_test
make with it: the recording holds every pool that the BUILD tests, each
with a readings file of every check that the build's listing names and
the symmetry check's, once; the comparison names each file that differs,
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
import unittest
from pathlib import Path

from framework_tests.private import python_baselines, python_baselines_pb2
from ledare.signoff import local_pool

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
        names = python_baselines.required()
        self.assertEqual(len(names), 10)
        for pool in baselines.pools:
            with self.subTest(block=pool.block, pdk=pool.pdk):
                self.assertEqual(sorted(r.of for r in pool.readings), names)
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
            name: f"{name}'s readings".encode() for name in python_baselines.required()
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

    def test_every_file_that_a_reader_wrote_is_compared(self) -> None:
        """A directory that a reader wrote its readings in, as local_pool's
        `written` gives it, with a file beyond them: the file is seen, by
        its name less `.binpb`."""
        directory = self.root / "readings"
        directory.mkdir()
        for name, data in self.files.items():
            (directory / f"{name}.binpb").write_bytes(data)
        (directory / "extra.binpb").write_bytes(b"x")
        found = list(local_pool.wrote("reader", directory, ["voltages"]).items())
        self.assertEqual(
            python_baselines.differences(self.pool, found),
            ["the programs wrote extra, which no pool reads"],
        )
        (directory / "extra.binpb").unlink()
        self.assertEqual(
            python_baselines.differences(
                self.pool,
                list(local_pool.wrote("reader", directory, ["voltages"]).items()),
            ),
            [],
        )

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


if __name__ == "__main__":
    _RECORDING = sys.argv[1]
    _POOLS = sys.argv[2:]
    del sys.argv[1:]
    unittest.main()
