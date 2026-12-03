# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crates waveforms_write and waveforms_read keep ngspice's own plots as
the tests' own reader (ledare/sim/raw_testing.py) reads them, bit for bit:
an RC's operating point, AC, DC and transient plots, both plots of its noise
analysis, its spectra ("Noise Spectral Density Curves", which Ledare reads
as the analysis's output) and its totals ("Integrated Noise"), and plots of
vectors that ngspice computes, signed zeros, infinities and NaNs, real and
complex, and a vector saved twice under one name, which ngspice writes here.
Each plot is written as an Arrow file from the raw file's values
(waveforms_from_raw), read back (waveforms_dump), and compared with the
oracle: its name, whether it is complex, its vectors' names, kinds and order,
each value's bits, a complex vector's two parts, and the first and the last
vector of each name."""

import errno
import os
import struct
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

import numpy as np
from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.sim import kernel, raw_testing

_FROM_RAW = own_path("ledare/sim/waveforms/waveforms_from_raw")
_DUMP = own_path("ledare/sim/waveforms/waveforms_dump")

# Every analysis that a session writes, and, after the operating point and
# after an AC analysis, vectors of signed zeros, infinities and a NaN, real
# and complex (`w` in the AC plot, whose real values ngspice writes as
# complex; and `c`, their product with v(out), which ngspice writes in a
# complex plot of its own, `constants`), with v(out) saved twice.
_DECK = """* an RC driven by a source of every analysis
V1 in 0 dc 1 ac 1 sin(0 1 1meg)
R1 in out 1k
C1 out 0 1n
.control
set filetype=binary
op
write op.raw
let z = vector(6)
let z[0] = -0
let z[2] = 1e308*10
let z[3] = -1e308*10
let z[4] = (1e308*10) - (1e308*10)
let z[5] = 42
write special.raw z v(out) v(out)
ac lin 6 1 6
setplot ac1
let w = real(frequency) * 0
let w[0] = -0
let w[2] = 1e308*10
let w[3] = -1e308*10
let w[4] = (1e308*10) - (1e308*10)
let w[5] = 42
let c = v(out) * w
write complex.raw c w v(out) v(out)
ac dec 10 1 1g
write ac.raw
dc V1 0 1 0.1
write dc.raw
tran 10n 2u
write tran.raw
noise v(out) V1 dec 10 1 1g
setplot noise1
write noise.raw
setplot previous
write spectra.raw
.endc
.end
"""

_FILES = ("op", "special", "complex", "ac", "dc", "tran", "noise", "spectra")


def _located(path: str) -> str:
    located = runfiles.Create()
    assert located is not None
    found = located.Rlocation(path)
    assert found is not None, path
    return found


class _Read:
    """What waveforms_dump printed of one Arrow file."""

    def __init__(self, printed: str) -> None:
        self.name = ""
        self.complex = False
        self.points = 0
        self.vectors: list[tuple[str, str]] = []
        self.bits: list[list[tuple[int, int]]] = []
        self.first: dict[str, int] = {}
        self.last: dict[str, int] = {}
        for line in printed.splitlines():
            word, _, rest = line.partition(" ")
            if word == "plot":
                self.name = rest
            elif word == "complex":
                self.complex = rest == "true"
            elif word == "points":
                self.points = int(rest)
            elif word == "vector":
                position, kind, name = rest.split(" ", 2)
                assert int(position) == len(self.vectors)
                self.vectors.append((name, kind))
                self.bits.append([])
            elif word in ("first", "last"):
                position, name = rest.split(" ", 1)
                (self.first if word == "first" else self.last)[name] = int(position)
            else:
                re, im = rest.split(" ")
                assert int(word) == len(self.bits[-1])
                self.bits[-1].append((int(re, 16), int(im, 16)))


def _bits(value: float) -> int:
    return int.from_bytes(struct.pack("<d", value), "little")


class WaveformsTest(unittest.TestCase):
    def _compare(self, plot: raw_testing.Plot, read: _Read, label: str) -> None:
        self.assertEqual(read.name, plot.name, label)
        self.assertEqual(read.complex, plot.complex, label)
        self.assertEqual(read.vectors, list(zip(plot.variables, plot.kinds)), label)
        for position, (values, own) in enumerate(
            zip(read.bits, plot.in_order, strict=True)
        ):
            self.assertEqual(len(values), len(own), (label, position))
            self.assertEqual(read.points, len(own), (label, position))
            expected = [
                (_bits(value.real), _bits(value.imag if plot.complex else 0.0))
                for value in own
            ]
            self.assertEqual(values, expected, (label, plot.variables[position]))
        for name in set(plot.variables):
            positions = [i for i, found in enumerate(plot.variables) if found == name]
            self.assertEqual(read.first[name], positions[0], (label, name))
            self.assertEqual(read.last[name], positions[-1], (label, name))

    def test_the_dump_maps_a_copy_of_its_input(self) -> None:
        """waveforms_dump maps a private copy of its input, not the input,
        so that the mapped reader's contract holds of whatever it is given:
        given a named pipe, which can't be mapped, and whose bytes it can
        read once, it prints what it prints of the file itself."""
        with tempfile.TemporaryDirectory() as directory:
            here = Path(directory)
            values = struct.pack("<6d", 0.0, 1.0, 1e-9, -0.0, 2e-9, float("inf"))
            (here / "two.raw").write_bytes(
                b"Title: * two vectors\nPlotname: Transient Analysis\n"
                b"Flags: real\nNo. Variables: 2\nNo. Points: 3\nVariables:\n"
                b"\t0\ttime\ttime\n\t1\tv(out)\tvoltage\nBinary:\n" + values
            )
            subprocess.run(
                [_located(_FROM_RAW), str(here / "two.raw"), str(here / "two_")],
                check=True,
                capture_output=True,
            )
            arrow = (here / "two_0.arrow").read_bytes()
            from_file = subprocess.run(
                [_located(_DUMP), str(here / "two_0.arrow")],
                check=True,
                capture_output=True,
                text=True,
            ).stdout
            pipe = here / "pipe.arrow"
            os.mkfifo(pipe)
            dump = subprocess.Popen(
                [_located(_DUMP), str(pipe)],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            # The pipe's write side opened without blocking, once the dump
            # has opened its read side: so that a dump that exits first
            # fails the test at once, saying why, and never leaves it
            # waiting.
            deadline = time.monotonic() + 60
            while True:
                try:
                    writing = os.open(pipe, os.O_WRONLY | os.O_NONBLOCK)
                    break
                except OSError as error:
                    if error.errno != errno.ENXIO:
                        raise
                if dump.poll() is not None:
                    _, err = dump.communicate()
                    self.fail(f"the dump exited before it read: {err}")
                if time.monotonic() > deadline:
                    dump.kill()
                    self.fail("the dump didn't open the pipe in 60 s")
                time.sleep(0.01)
            os.set_blocking(writing, True)
            with os.fdopen(writing, "wb") as stream:
                stream.write(arrow)
            out, err = dump.communicate(timeout=60)
            self.assertEqual(dump.returncode, 0, err)
            self.assertEqual(out, from_file)
            self.assertIn("vector 1 voltage v(out)", out)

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
            names = set()
            repeated = False
            specials: set[str] = set()
            complex_specials: set[str] = set()
            for stem in _FILES:
                raw = here / f"{stem}.raw"
                expected = raw_testing.plots(raw.read_bytes())
                prefix = here / f"{stem}_"
                subprocess.run(
                    [_located(_FROM_RAW), str(raw), str(prefix)],
                    check=True,
                    capture_output=True,
                    text=True,
                )
                for index, plot in enumerate(expected):
                    printed = subprocess.run(
                        [_located(_DUMP), f"{prefix}{index}.arrow"],
                        check=True,
                        capture_output=True,
                        text=True,
                    ).stdout
                    self._compare(plot, _Read(printed), f"{stem}.raw, plot {index}")
                    names.add(plot.name)
                    repeated |= len(set(plot.variables)) < len(plot.variables)
                    for own in plot.in_order:
                        parts = [np.real(own), np.imag(own)] if plot.complex else [own]
                        for part in parts:
                            found = _kinds_of_special(part)
                            specials |= found
                            if plot.complex:
                                complex_specials |= found
            # What the plots held: the five analyses, a repeated name, and
            # every special value, in a real plot and in a complex one.
            for analysis in (
                "Operating Point",
                "AC Analysis",
                "DC transfer characteristic",
                "Transient Analysis",
                "Integrated Noise",
                "Noise Spectral Density Curves",
            ):
                self.assertIn(analysis, names)
            self.assertTrue(repeated)
            self.assertEqual(specials, _SPECIALS)
            self.assertEqual(complex_specials, _SPECIALS)


_SPECIALS = {"-0.0", "inf", "-inf", "nan"}


def _kinds_of_special(values: np.ndarray) -> set[str]:
    """Which of a negative zero, an infinity of each sign and a NaN
    `values` holds."""
    found = set()
    for value in values.tolist():
        if value == 0.0 and np.signbit(value):
            found.add("-0.0")
        elif np.isnan(value):
            found.add("nan")
        elif np.isinf(value):
            found.add("inf" if value > 0 else "-inf")
    return found


if __name__ == "__main__":
    unittest.main()
