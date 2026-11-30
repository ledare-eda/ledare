# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests GF180MCU's LVS reader of the schematic (custom_classes.lvs) as
gf180mcu_klayout_lvs_resistor_m.patch patches it: a resistor's M is that
many parallel devices, each of the resistor's size, where the netlist
gives a positive integer, as a number or an expression; an M that is
false, unresolved, or not a positive integer fails the read rather than
giving one device; and the devices after the first are unnamed, so that
none takes the name of another device of the netlist, declared before or
after it.

Usage: gf180mcu_lvs_reader_test.py <strmrun> <driver> <PDK_ROOT>, each a
rlocation.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

STRMRUN = ""
DRIVER = ""
PDK_ROOT = ""

_CLASSES = "gf180mcuD/libs.tech/klayout/tech/lvs/rule_decks/custom_classes.lvs"


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _resistor(name: str, m: str) -> str:
    """A ppolyf_u 0.8 um wide and 5 um long, with `m` its M's text."""
    return f"{name} a b vss ppolyf_u W=0.8u L=5u {m}".rstrip()


class ReaderTest(unittest.TestCase):
    def _read(self, *lines: str) -> subprocess.CompletedProcess[str]:
        """Reads a subcircuit of `lines` with the reader."""
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            cdl = directory / "circuit.cdl"
            cdl.write_text("\n".join([".SUBCKT t a b vss", *lines, ".ENDS", ""]))
            classes = _runfile(PDK_ROOT).parent / _CLASSES
            command = [str(_runfile(STRMRUN)), str(_runfile(DRIVER))]
            command += ["-v", f"classes={classes}", "-v", f"input={cdl}"]
            return subprocess.run(
                command, cwd=directory, capture_output=True, text=True, timeout=60
            )

    def _devices(self, *lines: str) -> list[str]:
        """The devices that the reader makes of `lines`, by their names."""
        run = self._read(*lines)
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        names: list[str] = []
        for line in run.stdout.splitlines():
            name, width, length = line.split("|")
            self.assertAlmostEqual(float(width), 0.8)
            self.assertAlmostEqual(float(length), 5.0)
            names.append(name)
        return names

    def test_m_gives_parallel_devices(self) -> None:
        self.assertEqual(self._devices(_resistor("R1", "")), ["1"])
        for m in ("M=2", "m=2.0", "M={n*2}"):
            with self.subTest(m=m):
                devices = self._devices(".param n=1", _resistor("R1", m))
                self.assertEqual(devices, ["1", ""])

    def test_m_that_is_no_positive_integer_fails(self) -> None:
        for m in ("M={0>1}", "M={missing*2}", "M=0", "M=-2", "M=1.5", "M={1/0}"):
            with self.subTest(m=m):
                run = self._read(_resistor("R1", m))
                self.assertNotEqual(run.returncode, 0, run.stdout)
                self.assertIn("Resistor's M must be a positive integer", run.stderr)

    def test_devices_after_the_first_take_no_name(self) -> None:
        multiplied, other = _resistor("R1", "M=2"), _resistor("R1.2", "M=1")
        for lines in ((multiplied, other), (other, multiplied)):
            with self.subTest(first=lines[0]):
                devices = self._devices(*lines)
                self.assertEqual(sorted(devices), ["", "1", "1.2"])


if __name__ == "__main__":
    STRMRUN, DRIVER, PDK_ROOT = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
