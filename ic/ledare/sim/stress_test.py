"""Tests stress.py: BSIM4's stress form of a finger, and the extracted
module's fingers that it shifts."""

from __future__ import annotations

import math
import unittest

from ic.ledare.sim import stress
from ic.ledare.sim.gradient import Polarity

# SKY130's nfet_01v8 and pfet_01v8 (its cards and lod.spice), against a
# reference of 0.44 um.
_N = stress.Coefficients(
    kvth0=9.8e-9, ku0=-2.7e-8, wkvth0=2.0e-7, wku0=0.0, reference=4.4e-7
)
_P = stress.Coefficients(
    kvth0=3.29e-8, ku0=4.5e-8, wkvth0=2.0e-7, wku0=2.5e-7, reference=4.4e-7
)


class ShiftTest(unittest.TestCase):
    def test_a_finger_at_the_reference_is_as_it_was(self) -> None:
        for coefficients in (_N, _P):
            vth, mobility = stress.shift(coefficients, 1e-6, 2.8e-7, 4.4e-7, 4.4e-7)
            self.assertAlmostEqual(vth, 0.0, places=15)
            self.assertAlmostEqual(mobility, 1.0, places=15)

    def test_bsim4s_form(self) -> None:
        """A 1 um finger 0.28 um long, its active area 0.27 um on one side
        and 0.44 on the other: OD rises by 1/0.41 - 1/0.58 per um; the
        threshold by KVTH0 / 1.2 of it; the mobility by (1 + rho) /
        (1 + rho_ref)."""
        w, l = 1e-6, 2.8e-7
        od = 1 / (2.7e-7 + 1.4e-7) + 1 / (4.4e-7 + 1.4e-7)
        reference = 2 / (4.4e-7 + 1.4e-7)
        vth, mobility = stress.shift(_N, w, l, 2.7e-7, 4.4e-7)
        self.assertAlmostEqual(vth, 9.8e-9 / 1.2 * (od - reference), places=12)
        self.assertAlmostEqual(
            mobility, (1 - 2.7e-8 * od) / (1 - 2.7e-8 * reference), places=12
        )
        self.assertGreater(vth, 0.0)
        self.assertLess(mobility, 1.0)
        vth, mobility = stress.shift(_P, w, l, 2.7e-7, 4.4e-7)
        self.assertAlmostEqual(
            mobility,
            (1 + 4.5e-8 / 1.25 * od) / (1 + 4.5e-8 / 1.25 * reference),
            places=12,
        )
        self.assertGreater(mobility, 1.0)

    def test_scale_scales_the_coefficients(self) -> None:
        whole = stress.shift(_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7)
        half = stress.shift(_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7, scale=0.5)
        self.assertAlmostEqual(half[0], whole[0] / 2, places=15)
        self.assertEqual(
            stress.shift(_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7, scale=0.0), (0.0, 1.0)
        )


class StressedTest(unittest.TestCase):
    _CELLS: dict[str, tuple[Polarity, stress.Coefficients]] = {
        "nfet": ("nmos", _N),
        "pfet": ("pmos", _P),
    }

    def test_each_finger_of_a_cell_is_shifted_on_its_line(self) -> None:
        """An NMOS finger's gate goes through a source that lowers it by
        the rise of its |Vth|, a PMOS finger's through one that raises it
        by the fall of its |Vth|, which is the rise, with its sign, of an
        NMOS card's Vth0; each multiplier is its mobility's factor, times
        the one it had."""
        spice = (
            ".subckt cell a y vdd vss\n"
            "X0 y a vss vss nfet w=1u l=0.28u sa=2.7e-07 sb=4.4e-07\n"
            "X1 y a vdd vdd pfet m=2 w=1u l=0.28u sa=2.7e-07 sb=4.4e-07\n"
            "R0 a y 10\n"
            ".ends cell\n"
        )
        out = stress.stressed("cell", spice, self._CELLS, 1.0).splitlines()
        vth_n, mobility_n = stress.shift(_N, 1e-6, 2.8e-7, 2.7e-7, 4.4e-7)
        vth_p, mobility_p = stress.shift(_P, 1e-6, 2.8e-7, 2.7e-7, 4.4e-7)
        self.assertEqual(
            out[1],
            f"X0 y X0_stress_gate vss vss nfet w=1u l=0.28u sa=2.7e-07 sb=4.4e-07 m={mobility_n!r}",
        )
        self.assertEqual(out[2], f"VX0_stress a X0_stress_gate DC {vth_n!r}")
        self.assertEqual(
            out[3],
            f"X1 y X1_stress_gate vdd vdd pfet w=1u l=0.28u sa=2.7e-07 sb=4.4e-07 m={2 * mobility_p!r}",
        )
        # A PMOS card's Vth0 rises by vth_p, so its |Vth| falls by it: its
        # gate rises by -vth_p, its source's value -1 times the rise.
        self.assertEqual(out[4], f"VX1_stress a X1_stress_gate DC {vth_p!r}")
        self.assertEqual(out[5:], ["R0 a y 10", ".ends cell"])

    def test_lengths_in_the_netlists_unit(self) -> None:
        """Micrometres, as SKY130's netlists write them, give the same
        shift as metres."""
        microns = stress.stressed(
            "c", "X0 d g s b nfet w=1 l=0.28 sa=0.27 sb=0.44\n", self._CELLS, 1e-6
        )
        metres = stress.stressed(
            "c",
            "X0 d g s b nfet w=1e-6 l=2.8e-7 sa=2.7e-7 sb=4.4e-7\n",
            self._CELLS,
            1.0,
        )
        self.assertTrue(
            math.isclose(
                float(microns.split()[-1]), float(metres.split()[-1]), rel_tol=1e-12
            )
        )
        self.assertTrue(
            math.isclose(
                float(microns.splitlines()[0].split("m=")[1]),
                float(metres.splitlines()[0].split("m=")[1]),
                rel_tol=1e-12,
            )
        )

    def test_a_finger_without_sa_and_sb_or_of_another_cell_is_as_it_was(self) -> None:
        spice = "X0 d g s b nfet w=1u l=0.28u\nX1 d g s b nfet w=1u l=0.28u sa=0 sb=0\nX2 d g s b other w=1u l=1u sa=1u sb=1u\n"
        with self.assertRaisesRegex(ValueError, "X0 has no 'sa'"):
            stress.stressed("c", spice, self._CELLS, 1.0)
        kept = spice.split("\n", 1)[1]
        self.assertEqual(stress.stressed("c", kept, self._CELLS, 1.0), kept)

    def test_names_already_taken_are_skipped(self) -> None:
        spice = (
            "X0 d g s b nfet w=1u l=0.28u sa=1u sb=1u\nR9 X0_stress_gate VX0_stress 1\n"
        )
        out = stress.stressed("c", spice, self._CELLS, 1.0)
        self.assertIn("X0 d X0_stress_gate1 s b", out)
        self.assertIn("VX0_stress1 g X0_stress_gate1 DC", out)

    def test_names_taken_in_another_case_are_skipped(self) -> None:
        """SPICE compares names ignoring case, so a node `x0_stress_gate`
        is the node `X0_stress_gate`: the finger's gate and its source take
        others, and the resistor stays on its own nodes."""
        spice = (
            "X0 d g s b nfet w=1u l=0.28u sa=1u sb=1u\nR9 x0_STRESS_gate vx0_stress 1\n"
        )
        out = stress.stressed("c", spice, self._CELLS, 1.0).splitlines()
        self.assertTrue(out[0].startswith("X0 d X0_stress_gate1 s b "), out[0])
        self.assertTrue(out[1].startswith("VX0_stress1 g X0_stress_gate1 DC "), out[1])
        self.assertEqual(out[2], "R9 x0_STRESS_gate vx0_stress 1")
        names = {word.lower() for line in out for word in line.split()[:3]}
        self.assertIn("x0_stress_gate1", names)

    def test_the_fingers_that_it_shifts_are_counted(self) -> None:
        """`fingers` counts the lines that `stressed` shifts: a finger of
        a cell of the estimate's with SA and SB above 0 and one finger, not
        one without them, of several fingers or of another cell."""
        spice = (
            "X0 d g s b nfet w=1u l=0.28u sa=1u sb=1u\n"
            "X1 d g s b pfet w=1u l=0.28u sa=1u sb=0.5u m=2\n"
            "X2 d g s b nfet w=1u l=0.28u sa=0 sb=0\n"
            "X3 d g s b nfet w=1u l=0.28u sa=1u sb=1u nf=2\n"
            "X4 d g s b other w=1u l=1u sa=1u sb=1u\n"
            "R0 d g 1\n"
        )
        self.assertEqual(stress.fingers("c", spice, self._CELLS, 1.0), 2)
        shifted = stress.stressed("c", spice, self._CELLS, 1.0)
        self.assertEqual(shifted.count("_stress_gate DC"), 2)
        self.assertEqual(stress.fingers("c", spice, {}, 1.0), 0)


if __name__ == "__main__":
    unittest.main()
