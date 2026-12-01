# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crate raw_plot (raw_plot.rs) reads ngspice's own binary raw plots as
the tests' own reader (raw_testing.py) reads them, value for value: an RC's
operating point, AC, DC, transient and noise plots, which ngspice writes
here, read by both and compared to the bit (raw_plot_dump prints each value
as the shortest text that reads back as it). Until step 8 of
proposals/done/measurement_api.md, the oracle was rawfile.py's reader."""

import os
import struct
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.sim import kernel, raw_testing

_DUMP = own_path("ledare/sim/raw_plot_dump")

_DECK = """* an RC driven by a source of every analysis
V1 in 0 dc 1 ac 1 sin(0 1 1meg)
R1 in out 1k
C1 out 0 1n
.control
set filetype=binary
op
write op.raw
ac dec 10 1 1g
write ac.raw
dc V1 0 1 0.1
write dc.raw
tran 10n 2u
write tran.raw
noise v(out) V1 dec 10 1 1g
setplot noise1
write noise.raw
.endc
.end
"""


def _located(path: str) -> str:
    located = runfiles.Create()
    assert located is not None
    found = located.Rlocation(path)
    assert found is not None, path
    return found


def _dumped(path: Path) -> dict[str, list[list[tuple[float, float]]]]:
    """raw_plot's reading of `path`: each plot's name to its variables'
    values, in the file's order."""
    printed = subprocess.run(
        [_located(_DUMP), str(path)],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    plots: dict[str, list[list[tuple[float, float]]]] = {}
    current: list[list[tuple[float, float]]] = []
    names: list[str] = []
    for line in printed.splitlines():
        if line.startswith("plot "):
            current = []
            names = []
            plots[line.removeprefix("plot ")] = current
            continue
        name, point, re, im = line.split(" ")
        if not names or names[-1] != name:
            names.append(name)
            current.append([])
        assert int(point) == len(current[-1])
        current[-1].append((float(re), float(im)))
    return plots


class RawPlotTest(unittest.TestCase):
    def test_each_value_is_the_raw_files(self) -> None:
        ngspice, environment = kernel.ngspice()
        with tempfile.TemporaryDirectory() as directory:
            here = Path(directory)
            (here / ".spiceinit").write_text("set ngbehavior=hsa\n")
            (here / "deck.cir").write_text(_DECK)
            ran = subprocess.run(
                [ngspice, "-b", "deck.cir"],
                cwd=here,
                capture_output=True,
                text=True,
                timeout=300,
                env={**os.environ, **environment},
            )
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            kinds = set()
            for name in ("op", "ac", "dc", "tran", "noise"):
                data = (here / f"{name}.raw").read_bytes()
                expected = raw_testing.plots(data)
                found = _dumped(here / f"{name}.raw")
                self.assertEqual(list(found), [plot.name for plot in expected])
                for plot in expected:
                    vectors = found[plot.name]
                    self.assertEqual(len(vectors), len(plot.variables))
                    kinds.add(plot.name)
                    for values, variable in zip(vectors, plot.variables, strict=True):
                        own = plot.vectors[variable]
                        self.assertEqual(len(values), len(own), variable)
                        for (re, im), value in zip(values, own, strict=True):
                            self.assertEqual(
                                struct.pack("<2d", re, im),
                                struct.pack("<2d", value.real, value.imag),
                                variable,
                            )
            self.assertEqual(len(kinds), 5, kinds)


if __name__ == "__main__":
    unittest.main()
