# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Raw extraction repeatability for hierarchical duplicate coupling records
and array interactions. PEX flattens hierarchy, so these fixtures run extract
and both ext2spice visitors directly, in fresh Magic processes.

Usage: magic_coupling_test.py <pdk> <magic rlocation>
"""

from __future__ import annotations

import datetime
import os
import re
import sys
import tempfile
import unittest
from collections import defaultdict
from pathlib import Path
from unittest import mock

import gdstk
from python.runfiles import runfiles

from ledare.layout import magic_testing, names
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing


def write_fixture(pdk: pdk_lib.Pdk, path: Path, *, array: bool) -> str:
    """Write a connected fork clipped below its bridge, or a true AREF.

    Units below are micrometres. A 500 um bridge puts the fork's joining
    metal far outside the interaction with its parent's 20 um plate.
    In the local interaction window the one child net can become two
    NodeRegions which print the same full child net name.
    """
    layers = {layer.name: layer for layer in pdk.descriptor.layout.layers}
    lib = gdstk.Library(unit=1e-6, precision=1e-9)
    child = lib.new_cell("coupling_child")
    top = lib.new_cell("coupling_array" if array else "coupling_hierarchy")

    def paint(
        cell: gdstk.Cell, layer: str, box: tuple[float, float, float, float]
    ) -> None:
        number = layers[layer].gds
        cell.add(
            gdstk.rectangle(
                box[:2], box[2:], layer=number.layer, datatype=number.datatype
            )
        )

    def label(
        cell: gdstk.Cell, layer: str, point: tuple[float, float], name: str
    ) -> None:
        # Match the non-port net labels emitted by Ledare's GDS writer.
        number = layers[layer].gds
        mark = gdstk.Label(name, point, layer=number.layer, texttype=number.datatype)
        mark.set_gds_property(names.NET_LABEL_PROPERTY, names.NET_LABEL)
        cell.add(mark)

    if array:
        # Adjacent instances overlap on different planes: m2 of one
        # overlaps m1 of its right-hand neighbor.  These are array-to-array
        # interactions, even with no parent paint.
        paint(child, "m1", (0, 0, 8, 8))
        paint(child, "m2", (10, 2, 18, 6))
        label(child, "m1", (4, 4), "lo")
        label(child, "m2", (14, 4), "hi")
        reference = gdstk.Reference(child, columns=3, rows=2, spacing=(12, 6))
    else:
        paint(child, "m2", (2, 0, 4, 500))
        paint(child, "m2", (7, 0, 11, 500))
        paint(child, "m2", (2, 498, 11, 500))
        label(child, "m2", (5, 499), "b")
        paint(top, "m1", (0, 0, 14, 20))
        label(top, "m1", (1, 10), "a")
        reference = gdstk.Reference(child)
    reference.set_gds_property(names.INSTANCE_NAME_PROPERTY, "X1")
    top.add(reference)
    lib.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))
    return top.name


def caps(text: str) -> dict[tuple[str, str], list[float]]:
    """Group only for coverage assertions; raw files remain byte-exact."""
    grouped: dict[tuple[str, str], list[float]] = defaultdict(list)
    for line in text.splitlines():
        match = re.fullmatch(r'cap "([^"]+)" "([^"]+)" (\S+)', line)
        if match:
            a, b, value = match.groups()
            pair = (a, b) if a <= b else (b, a)
            grouped[pair].append(float(value))
    return dict(grouped)


def check_fixture(magic: Path, pdk: pdk_lib.Pdk, output: Path, *, array: bool) -> None:
    output.mkdir(parents=True, exist_ok=True)
    layout = output / "input.gds"
    top = write_fixture(pdk, layout, array=array)
    runs: list[dict[str, bytes]] = []
    for index, zone in enumerate(("UTC0", "JST-9", "EST5")):
        directory = output / f"run{index}"
        if directory.exists():
            raise RuntimeError(
                f"Use a new output directory; {directory} already exists"
            )
        script = (
            magic_testing.load_top_cell(layout)
            + """
extract do capacitance
extract do coupling
extract do adjust
extract all
ext2spice extresist off
ext2spice format ngspice
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice hierarchy off
ext2spice -o flat.spice
ext2spice hierarchy on
ext2spice -o hierarchical.spice
"""
        )
        # One run_magic call == one new subprocess; never reuse a loaded
        # database or files from an earlier run. magic_testing itself enforces TZ=UTC.
        with mock.patch.dict(os.environ, {"TZ": zone}):
            magic_testing.run_magic(magic, pdk, script, directory, parasitics=True)
        current = {
            str(path.relative_to(directory)): path.read_bytes()
            for path in directory.rglob("*")
            if path.is_file() and path.suffix in (".ext", ".spice")
        }
        required = {
            f"{top}.ext",
            "coupling_child.ext",
            "flat.spice",
            "hierarchical.spice",
        }
        if not required <= current.keys():
            raise AssertionError(
                f"Missing extraction output: {required - current.keys()}"
            )
        text = current[f"{top}.ext"].decode()
        records = caps(text)
        if not records:
            raise AssertionError("Fixture has no parent interaction coupling records")
        if array:
            if not re.search(
                r"^use coupling_child \S+"
                r"\[-?\d+:-?\d+:-?\d+\]\[-?\d+:-?\d+:-?\d+\] ",
                text,
                re.M,
            ):
                raise AssertionError("Magic did not retain the input as an array")
            if not any("[" in a and "[" in b for a, b in records):
                raise AssertionError("No coupling between array elements was emitted")
        elif not any(
            len(set(values)) >= 2 and any("/" in name for name in pair)
            for pair, values in records.items()
        ):
            raise AssertionError(
                "No hierarchical duplicate endpoint pair with unequal cap values"
            )
        for name in ("flat.spice", "hierarchical.spice"):
            if not re.search(rb"^C\S*\s", current[name], re.M):
                raise AssertionError(f"{name} has no coupling capacitors")
        runs.append(current)
    for index, result in enumerate(runs[1:], 1):
        if result.keys() != runs[0].keys():
            raise AssertionError(f"run{index}: output file set differs")
        for name, contents in result.items():
            if contents != runs[0][name]:
                raise AssertionError(f"run{index}: {name} differs byte-for-byte")


PDK = ""
MAGIC = ""


class MagicCouplingTest(unittest.TestCase):
    def _check(self, *, array: bool) -> None:
        files = runfiles.Create()
        assert files is not None
        located = files.Rlocation(MAGIC)
        assert located is not None
        with tempfile.TemporaryDirectory() as directory:
            check_fixture(
                Path(located), pdk_testing.load(PDK), Path(directory), array=array
            )

    def test_duplicate_hierarchical_endpoints(self) -> None:
        self._check(array=False)

    def test_array_interactions(self) -> None:
        self._check(array=True)


if __name__ == "__main__":
    PDK, MAGIC = sys.argv[1:3]
    unittest.main(argv=[sys.argv[0], *sys.argv[3:]])
