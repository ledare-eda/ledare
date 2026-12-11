# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The OTA's loop gain as a look's computed columns (proposals/done/looks.md, step
13), of an AC plot, whose vectors are complex: T / (1 - T) of the
follower's response T, as LoopGain computes it, written as its two parts,
and its magnitude, its level in dB and its phase, each real, written with
no imaginary part, as the frequency is. Each is held to the type's figures
of the same call, read without PyArrow: the magnitude at the lowest
frequency is the DC gain, the level in dB falls to 0 at the unity-gain
frequency, and 180 degrees plus the phase there is the phase margin, as
LoopGain interpolates them against the frequency's logarithm."""

import math
import struct
import subprocess
import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")


def parts(path: str) -> dict[str, tuple[list[float], list[float]]]:
    """Each vector of the AC plot's table at `path`, by its name: its real
    parts and its imaginary parts, as waveforms_dump prints them."""
    out = subprocess.run(
        [located(DUMPS.waveforms_dump), f"{located(DUMPS.tables)}/{path}"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    vectors: dict[str, tuple[list[float], list[float]]] = {}
    current: tuple[list[float], list[float]] = ([], [])
    for line in out.splitlines():
        fields = line.split(" ")
        if fields[0] == "vector":
            current = vectors.setdefault(fields[3], ([], []))
        elif fields[0].isdigit():
            current[0].append(struct.unpack(">d", bytes.fromhex(fields[1]))[0])
            current[1].append(struct.unpack(">d", bytes.fromhex(fields[2]))[0])
    return vectors


def figure(name: str) -> float:
    """The loop's figure `name` of the call, its value."""
    found = [
        f for f in DUMPS.table("figures.arrow").records() if f["field"] == f'"{name}"'
    ]
    assert len(found) == 1, found
    return float(found[0]["value"])


class LoopTablesTest(unittest.TestCase):
    def setUp(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [(p["call"], p["role"]) for p in plots],
            [('"frequency_response/1/loop/0"', '"ac"')],
        )
        self.plot = parts(plots[0]["file"].strip('"'))
        self.frequency = self.plot["frequency"][0]

    def test_the_loop_gain_is_complex_and_its_parts_real(self) -> None:
        self.assertEqual(
            list(self.plot),
            ["frequency", "v(out)", "loop_gain", "magnitude", "gain_db", "angle"],
        )
        self.assertEqual(
            DUMPS.kinds(DUMPS.table("plots.arrow").records()[0]["file"].strip('"')),
            {
                "frequency": "frequency",
                "v(out)": "voltage",
                "loop_gain": "computed",
                "magnitude": "computed",
                "gain_db": "computed",
                "angle": "computed",
            },
        )
        self.assertTrue(any(self.plot["loop_gain"][1]))
        for real in ("magnitude", "gain_db", "angle"):
            self.assertEqual(set(self.plot[real][1]), {0.0}, real)
        # Each row's magnitude is its loop gain's, by the C library's hypot,
        # as numpy's abs computes it, which Python's math.hypot may round
        # otherwise in the last bit; and its level 20 log10 of it.
        for (re, im), magnitude, level in zip(
            zip(*self.plot["loop_gain"], strict=True),
            self.plot["magnitude"][0],
            self.plot["gain_db"][0],
            strict=True,
        ):
            self.assertAlmostEqual(magnitude / math.hypot(re, im), 1.0, delta=1e-15)
            self.assertAlmostEqual(level, 20 * math.log10(magnitude), delta=1e-9)

    def test_the_dc_gain_is_the_magnitude_at_the_lowest_frequency(self) -> None:
        self.assertAlmostEqual(
            self.plot["magnitude"][0][0] / figure("dc_gain"), 1.0, delta=1e-12
        )

    def test_the_unity_gain_frequency_and_the_phase_margin_are_the_types(
        self,
    ) -> None:
        # Where the level falls through 0 dB, interpolated against the
        # frequency's logarithm, and the phase there, which is within -180
        # and 180 degrees, as the type's unwrapped phase is while the loop
        # gain's phase hasn't passed -180 degrees.
        logs = [math.log10(f) for f in self.frequency]
        levels = self.plot["gain_db"][0]
        angles = self.plot["angle"][0]
        k = next(k for k in range(len(levels) - 1) if levels[k] >= 0 > levels[k + 1])
        at = logs[k] + (logs[k + 1] - logs[k]) * levels[k] / (levels[k] - levels[k + 1])
        unity = 10**at
        self.assertAlmostEqual(unity / figure("unity_gain_frequency"), 1.0, delta=1e-9)
        angle = angles[k] + (angles[k + 1] - angles[k]) * (at - logs[k]) / (
            logs[k + 1] - logs[k]
        )
        self.assertAlmostEqual(180.0 + angle, figure("phase_margin"), delta=1e-6)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
